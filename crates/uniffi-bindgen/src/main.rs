mod arkts;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("arkts") {
        if let Err(e) = arkts::main(&args[2..]) {
            eprintln!("{e:#}");
            std::process::exit(1);
        }
        return;
    }
    uniffi::uniffi_bindgen_main()
}
