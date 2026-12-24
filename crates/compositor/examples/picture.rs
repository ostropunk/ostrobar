//! Saves a picture of every window in a folder: `cargo run -p ostrobar-compositor --example picture --
//! FOLDER`.
fn main() -> std::io::Result<()> {
    let Some(compositor) = ostrobar_compositor::current() else {
        return Err(std::io::Error::other("no compositor that's known"));
    };
    let folder = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| ".".into()));
    let windows: Vec<String> = compositor.state()?.windows.into_iter().map(|window| window.id).collect();
    println!("windows: {windows:?}");
    let save_picture = |window_id: &str, picture: ostrobar_compositor::picture::Picture| {
        let path = folder.join(format!("{window_id}.png"));
        println!("{} × {}: {:?}", picture.width, picture.height, picture.save(&path).map(|()| path));
    };
    ostrobar_compositor::picture::capture_windows(compositor.as_ref(), &windows, (512, 320), save_picture)
}
