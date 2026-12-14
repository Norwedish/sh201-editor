//! Shows which WinUSB driver the setup would install on each SH-201 device
//! node, also nodes of USB ports the SH-201 is not plugged into now. It only
//! reads: it builds a driver list and installs nothing.
//! `cargo run -p win-pnp --example winusb_driver`

#[cfg(windows)]
fn main() {
    let nodes = match win_pnp::all_sh201_nodes() {
        Ok(nodes) => nodes,
        Err(error) => {
            eprintln!("reading the device list failed: {error}");
            std::process::exit(1);
        }
    };
    if nodes.is_empty() {
        println!("Windows knows no SH-201 device node.");
    }
    for node in &nodes {
        println!(
            "{} {} driver: {:?}",
            node.instance_id,
            if node.present {
                "(plugged in)"
            } else {
                "(not plugged in)"
            },
            node.driver,
        );
        match win_pnp::winusb_driver(&node.instance_id) {
            Ok(driver) => println!(
                "  the setup would install \"{}\" from {}, section {}",
                driver.description, driver.inf_file, driver.section
            ),
            Err(error) => println!("  no WinUSB driver offered: {error}"),
        }
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("This example reads Windows' driver lists; it does nothing elsewhere.");
}
