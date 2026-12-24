//! Prints the state of the compositor, and then every change for a few seconds: `cargo run -p
//! ostrobar-compositor --example state`.
fn main() {
    let Some(compositor) = ostrobar_compositor::current() else {
        return println!("no compositor that's known");
    };
    println!("{:#?}", compositor.state());
    let changes = compositor.changes().expect("its changes");
    std::thread::spawn(move || changes.for_each(|change| println!("{change:?}")));
    std::thread::sleep(std::time::Duration::from_secs(3));
}
