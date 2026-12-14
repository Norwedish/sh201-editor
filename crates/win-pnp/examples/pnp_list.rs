//! Lists the USB device nodes as win-pnp reads them, and marks the SH-201.
//! For checking the PnP calls on a real PC:
//! `cargo run -p win-pnp --example pnp_list [-- --all]`. With `--all` it
//! also lists nodes of devices that are not plugged in. It only reads.

#[cfg(windows)]
fn main() {
    let all = std::env::args().any(|argument| argument == "--all");
    let nodes = match if all {
        win_pnp::all_sh201_nodes()
    } else {
        win_pnp::present_usb_nodes()
    } {
        Ok(nodes) => nodes,
        Err(error) => {
            eprintln!("reading the device list failed: {error}");
            std::process::exit(1);
        }
    };
    for node in &nodes {
        let mark = if win_pnp::is_sh201(&node.instance_id) {
            "SH-201"
        } else {
            "      "
        };
        println!(
            "{mark} {} {}\n       driver: {:?} from {}  problem: {:?}  location: {}\n       hardware IDs: {}",
            node.instance_id,
            if node.present { "" } else { "(not plugged in)" },
            node.driver,
            node.driver_inf.as_deref().unwrap_or("-"),
            node.problem,
            node.location.as_deref().unwrap_or("-"),
            node.hardware_ids.join(", "),
        );
    }
    if all {
        println!("{} SH-201 device nodes", nodes.len());
    } else {
        println!("{} USB device nodes plugged in", nodes.len());
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This example reads Windows' device list; it does nothing elsewhere.");
}
