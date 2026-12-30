#![expect(
    deprecated,
    reason = "libc marks its Mach bindings deprecated in favour of mach2"
)]

use std::ffi::c_void;
use std::mem::{MaybeUninit, size_of};

use crate::core_ticks::CoreTicks;
use crate::process_usage::{ProcessUsage, ThreadUsage};

pub(crate) fn core_ticks() -> Option<Vec<CoreTicks>> {
    let mut count: libc::natural_t = 0;
    let mut info: libc::processor_info_array_t = std::ptr::null_mut();
    let mut info_count: libc::mach_msg_type_number_t = 0;
    // SAFETY: the out-pointers point to live locals; the kernel allocates the array it returns.
    let status = unsafe {
        libc::host_processor_info(
            libc::mach_host_self(),
            libc::PROCESSOR_CPU_LOAD_INFO,
            &mut count,
            &mut info,
            &mut info_count,
        )
    };
    if status != libc::KERN_SUCCESS || info.is_null() {
        return None;
    }
    let length = info_count as usize;
    // SAFETY: the kernel returned `info_count` integers at `info`, `CPU_STATE_MAX` per CPU.
    let values = unsafe { std::slice::from_raw_parts(info, length) };
    let mut cores = Vec::with_capacity(count as usize);
    for cpu in values.as_chunks::<{ libc::CPU_STATE_MAX as usize }>().0 {
        let tick = |state: i32| cpu.get(state as usize).map_or(0, |value| *value as u32);
        cores.push(CoreTicks {
            user: u64::from(tick(libc::CPU_STATE_USER)),
            system: u64::from(tick(libc::CPU_STATE_SYSTEM)),
            nice: u64::from(tick(libc::CPU_STATE_NICE)),
            idle: u64::from(tick(libc::CPU_STATE_IDLE)),
        });
    }
    // SAFETY: the array came from the kernel in this task's address space, with this size.
    unsafe {
        let task = libc::mach_task_self();
        libc::vm_deallocate(
            task,
            info as libc::vm_address_t,
            length * size_of::<libc::integer_t>(),
        );
    }
    Some(cores)
}

pub fn process(pid: i32) -> Option<ProcessUsage> {
    let mut info = MaybeUninit::<libc::rusage_info_v2>::zeroed();
    // SAFETY: `info` is a buffer of the size the V2 flavour writes.
    let status = unsafe {
        libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V2,
            info.as_mut_ptr().cast::<libc::rusage_info_t>(),
        )
    };
    if status != 0 {
        return None;
    }
    // SAFETY: the call succeeded, so the kernel filled the buffer.
    let info = unsafe { info.assume_init() };
    let clock = timebase();
    Some(ProcessUsage {
        cpu_nanos: nanos(info.ri_user_time.saturating_add(info.ri_system_time), clock),
        rss_bytes: info.ri_resident_size,
        private_bytes: info.ri_phys_footprint,
    })
}

fn nanos(ticks: u64, (numer, denom): (u32, u32)) -> u64 {
    let scaled = u128::from(ticks) * u128::from(numer) / u128::from(denom);
    u64::try_from(scaled).unwrap_or(u64::MAX)
}

const PROC_PIDLISTTHREADS: i32 = 6;
const PROC_PIDTHREADINFO: i32 = 5;
const MOST_THREADS: usize = 1024;

pub fn threads(pid: i32) -> Vec<ThreadUsage> {
    let mut ids = vec![0u64; MOST_THREADS];
    let bytes = i32::try_from(ids.len() * size_of::<u64>()).unwrap_or(i32::MAX);
    // SAFETY: the buffer holds `bytes` bytes.
    let filled = unsafe {
        libc::proc_pidinfo(
            pid,
            PROC_PIDLISTTHREADS,
            0,
            ids.as_mut_ptr().cast::<c_void>(),
            bytes,
        )
    };
    ids.truncate(usize::try_from(filled).unwrap_or(0) / size_of::<u64>());
    ids.into_iter().filter_map(|id| thread(pid, id)).collect()
}

fn thread(pid: i32, id: u64) -> Option<ThreadUsage> {
    let mut info = MaybeUninit::<libc::proc_threadinfo>::zeroed();
    let size = i32::try_from(size_of::<libc::proc_threadinfo>()).ok()?;
    // SAFETY: `info` is a buffer of `size` bytes, the size of the flavour.
    let filled = unsafe {
        libc::proc_pidinfo(
            pid,
            PROC_PIDTHREADINFO,
            id,
            info.as_mut_ptr().cast::<c_void>(),
            size,
        )
    };
    if filled != size {
        return None;
    }
    // SAFETY: the kernel filled the whole buffer.
    let info = unsafe { info.assume_init() };
    let name: Vec<u8> = info
        .pth_name
        .iter()
        .take_while(|&&byte| byte != 0)
        .map(|&byte| byte as u8)
        .collect();
    Some(ThreadUsage {
        id,
        name: String::from_utf8_lossy(&name).into_owned(),
        cpu_nanos: nanos(
            info.pth_user_time.saturating_add(info.pth_system_time),
            timebase(),
        ),
    })
}

pub fn open_files(pid: i32) -> Option<usize> {
    let mut list = vec![0u8; descriptor_bytes(pid, &mut [])?];
    Some(descriptor_bytes(pid, &mut list)? / size_of::<libc::proc_fdinfo>())
}

fn descriptor_bytes(pid: i32, list: &mut [u8]) -> Option<usize> {
    let room = i32::try_from(list.len()).ok()?;
    let start = if list.is_empty() {
        std::ptr::null_mut()
    } else {
        list.as_mut_ptr().cast::<c_void>()
    };
    // SAFETY: `start` is null, which asks for the size, or points at `room` bytes.
    let bytes = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDLISTFDS, 0, start, room) };
    usize::try_from(bytes).ok().filter(|&bytes| bytes > 0)
}

fn timebase() -> (u32, u32) {
    let mut info = libc::mach_timebase_info { numer: 0, denom: 0 };
    // SAFETY: `info` is a live local the call fills.
    let status = unsafe { libc::mach_timebase_info(&mut info) };
    if status != 0 || info.denom == 0 {
        return (1, 1);
    }
    (info.numer, info.denom)
}

pub(crate) fn pids() -> Vec<i32> {
    let mut pids = vec![0i32; 8192];
    let bytes = i32::try_from(pids.len() * size_of::<i32>()).unwrap_or(i32::MAX);
    // SAFETY: the buffer holds `bytes` bytes.
    let count = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast::<c_void>(), bytes) };
    pids.truncate(usize::try_from(count).unwrap_or(0));
    pids.retain(|pid| *pid > 0);
    pids
}

pub(crate) fn name(pid: i32) -> Option<String> {
    let mut buffer = [0u8; 256];
    // SAFETY: the buffer holds 256 bytes.
    let length = unsafe { libc::proc_name(pid, buffer.as_mut_ptr().cast::<c_void>(), 256) };
    let length = usize::try_from(length).unwrap_or(0).min(buffer.len());
    (length > 0)
        .then(|| String::from_utf8_lossy(buffer.get(..length).unwrap_or_default()).into_owned())
}

pub fn load_average() -> Option<[f64; 3]> {
    let mut load = [0.0f64; 3];
    // SAFETY: the buffer holds three doubles.
    let filled = unsafe { libc::getloadavg(load.as_mut_ptr(), 3) };
    (filled == 3).then_some(load)
}
