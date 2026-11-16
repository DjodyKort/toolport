fn main() {
    let host = conduit_lib::plus_adapter::HostAdapter;
    println!("{}", toolport_plus_logic::status("toolportctl-a", &host));
}
