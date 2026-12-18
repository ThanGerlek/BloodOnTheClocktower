fn main() {
    if let Err(err) = play::main_args(std::env::args().skip(1)) {
        eprintln!("{err}");
        std::process::exit(1);
    }
}
