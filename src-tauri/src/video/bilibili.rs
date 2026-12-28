use tokio::process::Command;

pub(super) fn configure_download(command: &mut Command) {
    command
        .arg("-f")
        .arg("bv*[vcodec^=avc1]+ba[acodec^=mp4a]/bv*[vcodec^=avc1]+ba/bv*+ba/b")
        .args(["--merge-output-format", "mp4"]);
}
