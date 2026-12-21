use rezonator::schema::analyze_at;
use std::{env, fs, process::ExitCode};
fn run() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    const USAGE: &str = "用法: rezonator <光路.rez> [参考元件序号，从 1 开始，只计启用元件]";
    let path = args.next().ok_or(USAGE)?;
    if path == "--help" || path == "-h" {
        println!("{USAGE}");
        return Ok(());
    }
    let reference = args
        .next()
        .map(|n| {
            n.to_str()
                .and_then(|s| s.parse::<usize>().ok())
                .and_then(|i| i.checked_sub(1))
                .ok_or(USAGE)
        })
        .transpose()?;
    if args.next().is_some() {
        return Err("参数过多".into());
    }
    let input = fs::read_to_string(path).map_err(|e| e.to_string())?;
    for (name, result) in ["T", "S"].into_iter().zip(analyze_at(&input, reference)?) {
        let m = result.matrix;
        println!("{name}  A={} B={} C={} D={}", m.a, m.b, m.c, m.d);
        if result.resonator {
            println!("  g={}  稳定={}", m.stability(false), m.stable());
        }
        let b = result.beam;
        println!(
            "  光束半径={} m  波前曲率半径={} m  半发散角={} rad",
            b.radius, b.curvature, b.half_angle
        );
    }
    Ok(())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
