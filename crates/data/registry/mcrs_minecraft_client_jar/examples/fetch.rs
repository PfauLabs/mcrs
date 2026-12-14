use mcrs_minecraft_client_jar::{ClientJar, Download, Progress, vanilla_data};

fn main() {
    let mut download = Download::new(|_: &str| false);
    while !download.is_finished() {
        if let Err(error) = download.step() {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
    match vanilla_data(
        &ClientJar::InstalledOrDownloaded,
        None,
        &Progress::default(),
    ) {
        Ok(dir) => println!("{}", dir.display()),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    }
}
