//! Prints the compositor's state, then each change for a few seconds: `cargo run -p ostrobar-compositor --example state`.
fn main() {
    let Some(c) = ostrobar_compositor::current() else { return println!("no compositor that's known") };
    println!("{:#?}", c.state());
    let changes = c.changes().expect("its changes");
    std::thread::spawn(move || changes.for_each(|change| println!("{change:?}")));
    std::thread::sleep(std::time::Duration::from_secs(3));
}
