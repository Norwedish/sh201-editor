//! Lists the USB device nodes that are plugged in, as win-pnp reads them,
//! and marks the SH-201. For checking the PnP calls on a real PC:
//! `cargo run -p win-pnp --example pnp_list`. It only reads.

#[cfg(windows)]
fn main() {
    let nodes = match win_pnp::present_usb_nodes() {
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
            "{mark} {}  driver: {:?}  problem: {:?}  location: {}",
            node.instance_id,
            node.driver,
            node.problem,
            node.location.as_deref().unwrap_or("-"),
        );
    }
    println!("{} USB device nodes plugged in", nodes.len());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This example reads Windows' device list; it does nothing elsewhere.");
}
