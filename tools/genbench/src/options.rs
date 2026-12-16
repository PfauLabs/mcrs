use std::path::PathBuf;

pub struct Options {
    pub radius: i32,
    pub reps: u32,
    pub json: Option<PathBuf>,
    pub bin: Option<PathBuf>,
    pub cpus: Option<String>,
}

impl Options {
    pub const USAGE: &'static str = "usage: cargo run -p genbench --release -- [--radius R] [--reps N] [--json PATH] [--bin PATH] [--cpus LIST]";

    pub fn parse(args: &[String]) -> Result<Self, String> {
        let mut options = Self {
            radius: 64,
            reps: 1,
            json: None,
            bin: None,
            cpus: None,
        };
        let mut args = args.iter();
        while let Some(flag) = args.next() {
            let mut value = |name: &str| {
                args.next()
                    .cloned()
                    .ok_or_else(|| format!("{name} needs a value"))
            };
            match flag.as_str() {
                "--radius" => {
                    options.radius = value(flag)?
                        .parse()
                        .ok()
                        .filter(|radius| *radius > 0)
                        .ok_or("--radius is a positive number of chunks")?;
                }
                "--reps" => {
                    options.reps = value(flag)?
                        .parse()
                        .ok()
                        .filter(|reps| *reps > 0)
                        .ok_or("--reps is a positive number")?;
                }
                "--json" => options.json = Some(value(flag)?.into()),
                "--bin" => options.bin = Some(value(flag)?.into()),
                "--cpus" => options.cpus = Some(value(flag)?),
                other => return Err(format!("unknown argument {other}")),
            }
        }
        Ok(options)
    }
}
