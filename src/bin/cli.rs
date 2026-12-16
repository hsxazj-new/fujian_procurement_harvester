fn main() {
    std::process::exit(fujian_zfcg::run_cli(std::env::args_os().skip(1)));
}
