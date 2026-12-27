use std::cell::Cell;
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct Last {
    item: Cell<u64>,
    call: Cell<u64>,
    subscription: Cell<u64>,
}

#[derive(Clone, Default)]
pub struct Counter(Rc<Last>);

pub(crate) enum Numbers {
    Own(Last),
    Shared(Counter),
}

impl Default for Numbers {
    fn default() -> Numbers {
        Numbers::Own(Last::default())
    }
}

fn next(last: &Cell<u64>) -> u64 {
    let number = last.get() + 1;
    last.set(number);
    number
}

impl Numbers {
    fn last(&self) -> &Last {
        match self {
            Numbers::Own(last) => last,
            Numbers::Shared(counter) => &counter.0,
        }
    }

    pub fn next_item(&self) -> u64 {
        next(&self.last().item)
    }

    pub fn next_call(&self) -> u64 {
        next(&self.last().call)
    }

    pub fn next_subscription(&self) -> u64 {
        next(&self.last().subscription)
    }
}
