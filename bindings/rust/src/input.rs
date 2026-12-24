//! The user's input, as the application passes it on.

/// Defines a set of bits.
macro_rules! bits {
    ($(#[$doc:meta])* $name:ident { $($(#[$about:meta])* $flag:ident = $bit:expr;)* }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
        pub struct $name(pub(crate) u32);

        impl $name {
            /// None of them.
            pub const NONE: $name = $name(0);
            $($(#[$about])* pub const $flag: $name = $name($bit);)*
        }

        impl std::ops::BitOr for $name {
            type Output = $name;

            fn bitor(self, other: $name) -> $name {
                $name(self.0 | other.0)
            }
        }

        impl std::ops::BitOrAssign for $name {
            fn bitor_assign(&mut self, other: $name) {
                self.0 |= other.0;
            }
        }
    };
}
pub(crate) use bits;

bits! {
    /// The modifier keys held: `Mods::SHIFT | Mods::ALT`.
    Mods {
        /// Shift.
        SHIFT = 1;
        /// Control.
        CONTROL = 2;
        /// Alt, a Mac's Option.
        ALT = 4;
        /// A Mac's Command, the Windows key.
        SUPER = 8;
    }
}

/// A button of the mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum Button {
    Left = 0,
    Right = 1,
    Middle = 2,
}

/// What a wheel's turn is counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelUnit {
    /// A mouse wheel's notches.
    Notches = 0,
    /// A trackpad's CSS pixels.
    Pixels = 1,
}

/// What happens to a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(missing_docs)]
pub enum KeyAction {
    Up = 0,
    Down = 1,
    Repeat = 2,
}

/// A key, by its place on the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key<'a> {
    /// Its `KeyboardEvent.code` name, which is also winit's: "KeyA", "Digit1", "Enter", "ArrowLeft". A name the library does
    /// not know is a key without a place: the page is told of it all the same.
    Code(&'a str),
    /// GLFW's number.
    Number(u32),
}

impl<'a> From<&'a str> for Key<'a> {
    fn from(code: &'a str) -> Key<'a> {
        Key::Code(code)
    }
}

impl From<u32> for Key<'_> {
    fn from(number: u32) -> Self {
        Key::Number(number)
    }
}
