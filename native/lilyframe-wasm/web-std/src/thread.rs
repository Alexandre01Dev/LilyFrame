//! No threads: what one would do is done at once, by who asks for it. A worker that waits for its work on a channel would
//! wait for ever: none of those is on a page's way here (`Builder::spawn` with a loop is refused by its caller).

pub use ::std::thread::*;

use ::std::cell::RefCell;
use ::std::io;
use ::std::num::NonZeroUsize;
use ::std::rc::Rc;
use ::std::time::Duration;

/// A thread that is over.
pub struct JoinHandle<T>(T, Thread);

impl<T> JoinHandle<T> {
    pub fn join(self) -> Result<T> {
        Ok(self.0)
    }

    pub fn is_finished(&self) -> bool {
        true
    }

    pub fn thread(&self) -> &Thread {
        &self.1
    }
}

pub fn spawn<F: FnOnce() -> T, T>(work: F) -> JoinHandle<T> {
    JoinHandle(work(), current())
}

#[derive(Debug, Default)]
pub struct Builder;

impl Builder {
    pub fn new() -> Builder {
        Builder
    }

    pub fn name(self, _: String) -> Builder {
        self
    }

    pub fn stack_size(self, _: usize) -> Builder {
        self
    }

    pub fn spawn<F: FnOnce() -> T, T>(self, work: F) -> io::Result<JoinHandle<T>> {
        Ok(spawn(work))
    }

    pub fn spawn_scoped<'s, 'e, F: FnOnce() -> T + 's, T: 's>(self, scope: &'s Scope<'s, 'e>, work: F) -> io::Result<ScopedJoinHandle<'s, T>> {
        Ok(scope.spawn(work))
    }
}

pub struct Scope<'s, 'e: 's>(::std::marker::PhantomData<(&'s mut &'s (), &'e mut &'e ())>);

pub struct ScopedJoinHandle<'s, T>(Rc<RefCell<Option<T>>>, ::std::marker::PhantomData<&'s ()>);

impl<T> ScopedJoinHandle<'_, T> {
    pub fn join(self) -> Result<T> {
        Ok(self.0.take().expect("joined once"))
    }

    pub fn is_finished(&self) -> bool {
        true
    }
}

impl<'s> Scope<'s, '_> {
    pub fn spawn<F: FnOnce() -> T + 's, T: 's>(&'s self, work: F) -> ScopedJoinHandle<'s, T> {
        ScopedJoinHandle(Rc::new(RefCell::new(Some(work()))), ::std::marker::PhantomData)
    }
}

pub fn scope<'e, F, T>(run: F) -> T
where
    F: for<'s> FnOnce(&'s Scope<'s, 'e>) -> T,
{
    run(&Scope(::std::marker::PhantomData))
}

pub fn available_parallelism() -> io::Result<NonZeroUsize> {
    Ok(NonZeroUsize::MIN)
}

/// (Nobody else could work meanwhile.)
pub fn sleep(_: Duration) {}
