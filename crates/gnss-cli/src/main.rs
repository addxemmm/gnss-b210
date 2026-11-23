use gnss_core::{lla_to_ecef, VERSION};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--version" || a == "-V") {
        println!("gnss-sim {VERSION}");
        return;
    }
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("gnss-sim {VERSION}");
        println!("Usage: gnss-sim --scene scene.json --out out/");
        println!("(Stage D: L1 C/A core)");
        return;
    }
    // Placeholder: prove the core is linked.
    let p = lla_to_ecef(31.2304, 121.4737, 10.0);
    println!("gnss-sim {VERSION}");
    println!("Shanghai ECEF: {:.3}, {:.3}, {:.3}", p[0], p[1], p[2]);
    println!("No scene generation yet (Stage D).");
}
