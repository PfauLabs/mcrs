use mcrs_minecraft_client_jar::{ClientJar, Download, Progress, vanilla_pack};

fn main() {
    let mut download = Download::new(|_: &str| false);
    while !download.is_finished() {
        if let Err(error) = download.step() {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
    if let Err(error) = vanilla_pack(&ClientJar::InstalledOrDownloaded, &Progress::default()) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}
