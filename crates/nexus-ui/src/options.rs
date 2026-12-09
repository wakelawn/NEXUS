use nexus_core::demo::Scenario;
use std::ffi::OsString;

#[derive(Default)]
pub struct Options {
    pub live: bool,
    pub scenario: Option<Scenario>,
    pub monitor: Option<i32>,
    pub offset: i32,
    pub companion: bool,
    pub reduced_motion: bool,
}

impl Options {
    pub fn parse(mut args: impl Iterator<Item = OsString>) -> Result<Option<Self>, String> {
        let mut options = Self::default();
        while let Some(arg) = args.next() {
            match arg.to_str() {
                Some("--help" | "-h") => {
                    println!(
                        "NEXUS · native task island\n\nUsage: nexus [monitor | --scenario run|review|disconnect|expire|malformed|blocked]\n             [--companion] [--monitor INDEX] [--offset PX] [--reduced-motion]\n       nexus start|stop|status|doctor|tasks|history|agents|permissions\n       nexus run -- PROGRAM [ARG ...]\n       nexus task create|update|complete"
                    );
                    return Ok(None);
                }
                Some("--version") => {
                    println!("nexus {}", env!("CARGO_PKG_VERSION"));
                    return Ok(None);
                }
                Some("monitor") => options.live = true,
                Some("--companion") => options.companion = true,
                Some("--reduced-motion") => options.reduced_motion = true,
                Some("--monitor" | "--offset") => {
                    let Some(value) = args.next().and_then(|s| s.to_str()?.parse::<i32>().ok())
                    else {
                        return Err(format!("{arg:?} requires a non-negative integer"));
                    };
                    if !(0..=1024).contains(&value) {
                        return Err(format!("{arg:?} must be between 0 and 1024"));
                    }
                    if arg == "--monitor" {
                        options.monitor = Some(value);
                    } else {
                        options.offset = value;
                    }
                }
                Some("--scenario") => {
                    options.scenario =
                        Some(match args.next().as_deref().and_then(|s| s.to_str()) {
                            Some("run") => Scenario::Run,
                            Some("review") => Scenario::Review,
                            Some("disconnect") => Scenario::Disconnect,
                            Some("expire") => Scenario::Expire,
                            Some("malformed") => Scenario::Malformed,
                            Some("blocked") => Scenario::Blocked,
                            _ => return Err("unknown demo scenario; see --help".into()),
                        });
                }
                _ => return Err(format!("unknown argument {arg:?}; see --help")),
            }
        }
        if options.live && options.scenario.is_some() {
            return Err("monitor and --scenario cannot be combined".into());
        }
        Ok(Some(options))
    }
}
