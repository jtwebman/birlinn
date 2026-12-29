use birlinn::{
    Provider, Service,
    plugins::{Contract, Plugin, Registry, StartError},
};
use std::{cell::Cell, rc::Rc};

struct Node<const ID: u16>;
impl<const ID: u16> Service for Node<ID> {
    type Request = ();
    type Response = ();
    type Error = std::convert::Infallible;
}
impl<const ID: u16> Contract for Node<ID> {
    const ID: &'static str = "test.node";
    const VERSION: u16 = ID + 1;
}
impl<const ID: u16> Provider<Node<ID>> for Node<ID> {
    fn handle(&mut self, _: ()) -> Result<(), std::convert::Infallible> {
        Ok(())
    }
}

fn register<const ID: u16>(r: &mut Registry, mask: u8, running: Rc<Cell<u8>>) {
    let mut plugin = Plugin::new::<Node<ID>, _>("test", move |_| {
        assert_eq!(running.get() & mask, mask);
        running.set(running.get() | (1 << ID));
        Ok(Node::<ID>)
    });
    if mask & 1 != 0 {
        plugin = plugin.requires::<Node<0>>();
    }
    if mask & 2 != 0 {
        plugin = plugin.requires::<Node<1>>();
    }
    if mask & 4 != 0 {
        plugin = plugin.requires::<Node<2>>();
    }
    r.register(plugin);
}

pub fn check(data: &[u8]) {
    let Some(bits) = data.first_chunk::<3>() else {
        return;
    };
    let mut paths = bits.map(|b| b & 7);
    let mut registry = Registry::new();
    let running = Rc::new(Cell::new(0));
    register::<0>(&mut registry, paths[0], running.clone());
    register::<1>(&mut registry, paths[1], running.clone());
    register::<2>(&mut registry, paths[2], running.clone());

    // Independent cycle oracle using transitive closure.
    for k in 0..3 {
        for i in 0..3 {
            if paths[i] & (1 << k) != 0 {
                paths[i] |= paths[k];
            }
        }
    }
    if (0..3).any(|i| paths[i] & (1 << i) != 0) {
        assert!(matches!(registry.start(), Err(StartError::Cycle(_))));
        assert_eq!(running.get(), 0);
    } else {
        let services = registry.start().expect("acyclic graph should start");
        assert_eq!(services.providers().count(), 3);
        assert_eq!(running.get(), 7);
    }
}
