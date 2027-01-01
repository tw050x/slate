//! Turns keys, mouse events and pastes into the bytes a terminal program expects.

use alacritty_terminal::term::TermMode;
use winit::keyboard::{Key, ModifiersState, NamedKey};

/// Encode a key press. `text` is what the key would type, with option already applied, so
/// option+3 types `#` on a UK keyboard.
pub fn key(key: &Key, text: Option<&str>, mods: ModifiersState, mode: TermMode) -> Option<Vec<u8>> {
    // Mac text-editing shortcuts, translated to what shells understand.
    let only = |m| mods == m;
    if let Key::Named(named) = key {
        let bytes: Option<&[u8]> = match named {
            NamedKey::ArrowLeft if only(ModifiersState::SUPER) => Some(b"\x01"),
            NamedKey::ArrowRight if only(ModifiersState::SUPER) => Some(b"\x05"),
            NamedKey::Backspace if only(ModifiersState::SUPER) => Some(b"\x15"),
            NamedKey::ArrowLeft if only(ModifiersState::ALT) => Some(b"\x1bb"),
            NamedKey::ArrowRight if only(ModifiersState::ALT) => Some(b"\x1bf"),
            NamedKey::Backspace if only(ModifiersState::ALT) => Some(b"\x1b\x7f"),
            _ => None,
        };
        if let Some(bytes) = bytes {
            return Some(bytes.to_vec());
        }
    }
    if mods.super_key() {
        return None;
    }

    if let Key::Named(named) = key
        && let Some(bytes) = named_key(*named, mods, mode)
    {
        return Some(bytes);
    }

    if mods.control_key()
        && let Some(byte) = control_byte(key)
    {
        return Some(vec![byte]);
    }
    text.filter(|t| !t.is_empty())
        .map(|t| t.as_bytes().to_vec())
}

fn named_key(key: NamedKey, mods: ModifiersState, mode: TermMode) -> Option<Vec<u8>> {
    let modifier =
        1 + mods.shift_key() as u8 + 2 * mods.alt_key() as u8 + 4 * mods.control_key() as u8;

    // Cursor-style keys: CSI X, SS3 X in application mode, CSI 1;mod X with modifiers.
    let cursor = |c: char| {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{c}")
        } else if mode.contains(TermMode::APP_CURSOR) {
            format!("\x1bO{c}")
        } else {
            format!("\x1b[{c}")
        }
    };
    let function = |c: char| {
        if modifier > 1 {
            format!("\x1b[1;{modifier}{c}")
        } else {
            format!("\x1bO{c}")
        }
    };
    let tilde = |n: u8| {
        if modifier > 1 {
            format!("\x1b[{n};{modifier}~")
        } else {
            format!("\x1b[{n}~")
        }
    };

    let s = match key {
        NamedKey::Enter if mods.alt_key() => "\x1b\r".into(),
        // A new line without submitting, in slate's input field and in programs like Claude
        // Code. Escape would mean something else to full-screen programs such as vim.
        NamedKey::Enter if mods.shift_key() && !mode.contains(TermMode::ALT_SCREEN) => {
            "\x1b\r".into()
        }
        NamedKey::Enter => "\r".into(),
        NamedKey::Tab if mods.shift_key() => "\x1b[Z".into(),
        NamedKey::Tab => "\t".into(),
        NamedKey::Escape => "\x1b".into(),
        NamedKey::Backspace if mods.control_key() => "\x08".into(),
        NamedKey::Backspace => "\x7f".into(),
        NamedKey::ArrowUp => cursor('A'),
        NamedKey::ArrowDown => cursor('B'),
        NamedKey::ArrowRight => cursor('C'),
        NamedKey::ArrowLeft => cursor('D'),
        NamedKey::Home => cursor('H'),
        NamedKey::End => cursor('F'),
        NamedKey::Insert => tilde(2),
        NamedKey::Delete => tilde(3),
        NamedKey::PageUp => tilde(5),
        NamedKey::PageDown => tilde(6),
        NamedKey::F1 => function('P'),
        NamedKey::F2 => function('Q'),
        NamedKey::F3 => function('R'),
        NamedKey::F4 => function('S'),
        NamedKey::F5 => tilde(15),
        NamedKey::F6 => tilde(17),
        NamedKey::F7 => tilde(18),
        NamedKey::F8 => tilde(19),
        NamedKey::F9 => tilde(20),
        NamedKey::F10 => tilde(21),
        NamedKey::F11 => tilde(23),
        NamedKey::F12 => tilde(24),
        _ => return None,
    };
    Some(s.into_bytes())
}

fn control_byte(key: &Key) -> Option<u8> {
    let c = match key {
        Key::Named(NamedKey::Space) => ' ',
        Key::Character(s) => s.chars().next()?,
        _ => return None,
    };
    match c {
        'a'..='z' | 'A'..='Z' | '[' | '\\' | ']' | '^' | '_' => Some(c as u8 & 0x1f),
        ' ' | '@' => Some(0),
        '-' | '/' => Some(0x1f),
        _ => None,
    }
}

pub fn paste(text: &str, mode: TermMode) -> Vec<u8> {
    if mode.contains(TermMode::BRACKETED_PASTE) {
        // Dropping ESC stops pasted text from ending the bracket early and running commands.
        format!("\x1b[200~{}\x1b[201~", text.replace('\x1b', "")).into_bytes()
    } else {
        text.replace("\r\n", "\r").replace('\n', "\r").into_bytes()
    }
}

/// Encode a mouse event for programs that asked for them. `column` and `line` are zero based.
pub fn mouse(
    button: u8,
    pressed: bool,
    column: usize,
    line: usize,
    mods: ModifiersState,
    mode: TermMode,
) -> Option<Vec<u8>> {
    let mods =
        4 * mods.shift_key() as u8 + 8 * mods.alt_key() as u8 + 16 * mods.control_key() as u8;
    let (x, y) = (column + 1, line + 1);
    if mode.contains(TermMode::SGR_MOUSE) {
        let end = if pressed { 'M' } else { 'm' };
        return Some(format!("\x1b[<{};{x};{y}{end}", button + mods).into_bytes());
    }
    // The original encoding cannot express positions past 223.
    if x > 223 || y > 223 {
        return None;
    }
    let button = if pressed { button } else { 3 };
    Some(vec![
        0x1b,
        b'[',
        b'M',
        32 + button + mods,
        32 + x as u8,
        32 + y as u8,
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: ModifiersState = ModifiersState::empty();
    const CTRL: ModifiersState = ModifiersState::CONTROL;
    const ALT: ModifiersState = ModifiersState::ALT;
    const SHIFT: ModifiersState = ModifiersState::SHIFT;
    const CMD: ModifiersState = ModifiersState::SUPER;

    fn ch(c: &str, text: &str, mods: ModifiersState) -> Option<Vec<u8>> {
        key(&Key::Character(c.into()), Some(text), mods, TermMode::NONE)
    }

    fn named(k: NamedKey, mods: ModifiersState, mode: TermMode) -> Vec<u8> {
        key(&Key::Named(k), None, mods, mode).unwrap()
    }

    #[test]
    fn typing() {
        assert_eq!(ch("a", "a", NONE).unwrap(), b"a");
        assert_eq!(ch("é", "é", NONE).unwrap(), "é".as_bytes());
        assert_eq!(ch("#", "#", ALT).unwrap(), b"#");
        assert_eq!(ch("c", "c", CTRL).unwrap(), b"\x03");
        assert_eq!(ch("[", "[", CTRL).unwrap(), b"\x1b");
        assert_eq!(ch("x", "x", CMD), None);
    }

    #[test]
    fn named_keys() {
        use NamedKey::*;
        assert_eq!(named(ArrowUp, NONE, TermMode::NONE), b"\x1b[A");
        assert_eq!(named(ArrowUp, NONE, TermMode::APP_CURSOR), b"\x1bOA");
        assert_eq!(named(ArrowUp, CTRL, TermMode::APP_CURSOR), b"\x1b[1;5A");
        assert_eq!(named(Tab, SHIFT, TermMode::NONE), b"\x1b[Z");
        assert_eq!(named(Enter, NONE, TermMode::NONE), b"\r");
        assert_eq!(named(Enter, SHIFT, TermMode::NONE), b"\x1b\r");
        assert_eq!(named(Enter, SHIFT, TermMode::ALT_SCREEN), b"\r");
        assert_eq!(named(Delete, NONE, TermMode::NONE), b"\x1b[3~");
        assert_eq!(named(Space, CTRL, TermMode::NONE), b"\0");
        assert_eq!(named(ArrowLeft, ALT, TermMode::NONE), b"\x1bb");
        assert_eq!(named(ArrowRight, CMD, TermMode::NONE), b"\x05");
    }

    #[test]
    fn pasting() {
        assert_eq!(paste("a\r\nb\nc", TermMode::NONE), b"a\rb\rc");
        assert_eq!(
            paste("x\x1b[201~y\n", TermMode::BRACKETED_PASTE),
            b"\x1b[200~x[201~y\n\x1b[201~"
        );
    }

    #[test]
    fn mouse_reports() {
        let sgr = TermMode::SGR_MOUSE;
        assert_eq!(mouse(0, true, 0, 4, NONE, sgr).unwrap(), b"\x1b[<0;1;5M");
        assert_eq!(mouse(0, false, 0, 4, CTRL, sgr).unwrap(), b"\x1b[<16;1;5m");
        assert_eq!(
            mouse(0, true, 0, 0, NONE, TermMode::NONE).unwrap(),
            b"\x1b[M !!"
        );
        assert_eq!(mouse(0, true, 300, 0, NONE, TermMode::NONE), None);
    }
}
