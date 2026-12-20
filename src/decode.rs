use std::io::Write;
pub fn benchmark(args: &[String]) -> std::io::Result<()> {
    let invalid = || {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "decode <cpu|gpu> <h264|hevc|av1> <file>",
        )
    };
    let [cmd, backend, codec, file] = args else {
        return Err(invalid());
    };
    if cmd != "decode" || !matches!(codec.as_str(), "h264" | "hevc" | "av1") {
        return Err(invalid());
    }
    let path = std::fs::canonicalize(file)?;
    let mut ff = std::process::Command::new("ffmpeg");
    ff.args(["-hide_banner", "-benchmark", "-hwaccel"]);
    match backend.as_str() {
        "cpu" => {
            ff.arg("none");
        }
        "gpu" => {
            ff.args(["d3d11va", "-hwaccel_output_format", "d3d11"]);
        }
        _ => return Err(invalid()),
    }
    let decoder = if codec == "av1" && backend == "cpu" {
        "libaom-av1"
    } else {
        codec
    };
    let output = ff
        .args(["-c:v", decoder, "-i"])
        .arg(path)
        .args(["-map", "0:v:0", "-an", "-f", "null", "-"])
        .output()?;
    std::io::stderr().write_all(&output.stderr)?;
    if backend == "gpu"
        && !String::from_utf8_lossy(&output.stderr).contains("wrapped_avframe, d3d11")
    {
        return Err(std::io::Error::other("D3D11 output not confirmed"));
    }
    if output.status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("FFmpeg failed"))
    }
}
