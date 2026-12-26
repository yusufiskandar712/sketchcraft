//! Everything that has a name and can have a shortcut. Menus, keys and tests all go through [`Command`].

use crate::tools::Tool;
use eframe::egui::{Key, KeyboardShortcut, Modifiers};
use std::collections::BTreeMap;

macro_rules! commands {
    ($($id:ident $name:literal $keys:literal)*) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Command { $($id),* }
        impl Command {
            pub const ALL: &[Command] = &[$(Command::$id),*];
            pub fn name(self) -> &'static str {
                match self { $(Command::$id => $name),* }
            }
            /// The word that settings use.
            pub fn id(self) -> &'static str {
                match self { $(Command::$id => stringify!($id)),* }
            }
            fn default_keys(self) -> &'static str {
                match self { $(Command::$id => $keys),* }
            }
        }
    };
}

commands! {
    New "New drawing" "Ctrl+N"
    Open "Open" "Ctrl+O"
    Save "Save" "Ctrl+S"
    SaveAs "Save as" "Ctrl+Shift+S"
    Export "Export" "Ctrl+Shift+E"
    PlaceImage "Place image as layer" "Ctrl+Shift+P"
    CloseDrawing "Close drawing" "Ctrl+W"
    NextDrawing "Next drawing" "Ctrl+Tab"
    Home "Home" "Ctrl+H"
    Settings "Settings" "Ctrl+,"
    Undo "Undo" "Ctrl+Z"
    Redo "Redo" "Ctrl+Shift+Z"
    CopyAll "Copy all layers" "Ctrl+Shift+C"
    PasteInPlace "Paste in place" "Ctrl+Shift+V"
    Clear "Clear" "Delete"
    FillColor "Fill with color" "Alt+Backspace"
    SelectAll "Select all" "Ctrl+A"
    Deselect "Deselect" "Ctrl+D"
    InvertSelection "Invert selection" "Ctrl+Shift+I"
    SelectLayer "Select layer content" ""
    Brush "Brush" "B"
    Eraser "Eraser" "E"
    Smudge "Smudge" "S"
    Transform "Transform" "V"
    Liquify "Liquify" "W"
    Select "Select" "M"
    Fill "Fill" "G"
    Shapes "Shapes" "U"
    Eyedropper "Eyedropper" "I"
    Smaller "Smaller brush" "["
    Larger "Larger brush" "]"
    SwapColors "Swap colors" "X"
    AddLayer "New layer" "Ctrl+Shift+N"
    DuplicateLayer "Duplicate layer" "Ctrl+J"
    DeleteLayer "Delete layer" "Ctrl+Delete"
    GroupLayers "Group layers" "Ctrl+G"
    Ungroup "Ungroup" "Ctrl+Shift+G"
    MergeLayers "Merge layers" "Ctrl+E"
    Flatten "Flatten drawing" ""
    LayerUp "Move layer up" "Ctrl+]"
    LayerDown "Move layer down" "Ctrl+["
    ClipLayer "Clip to layer below" "Ctrl+Alt+G"
    AddMask "Add mask" ""
    TurnRight "Turn canvas right" ""
    TurnLeft "Turn canvas left" ""
    TurnHalf "Turn canvas half around" ""
    FlipHorizontal "Flip canvas left to right" ""
    FlipVertical "Flip canvas top to bottom" ""
    CanvasSize "Canvas size" ""
    ImageSize "Image size" ""
    ZoomIn "Zoom in" "Ctrl+Equals"
    ZoomOut "Zoom out" "Ctrl+Minus"
    Fit "Fit to window" "Ctrl+0"
    FullSize "Full size" "Ctrl+1"
    MirrorView "Mirror view" "H"
    ResetRotation "Straighten view" "Ctrl+R"
    HidePanels "Hide panels" "Tab"
    FullScreen "Full screen" "F11"
}

impl Command {
    pub fn tool(self) -> Option<Tool> {
        Some(match self {
            Command::Brush => Tool::Brush,
            Command::Eraser => Tool::Eraser,
            Command::Smudge => Tool::Smudge,
            Command::Transform => Tool::Transform,
            Command::Liquify => Tool::Liquify,
            Command::Select => Tool::Select,
            Command::Fill => Tool::Fill,
            Command::Shapes => Tool::Shapes,
            Command::Eyedropper => Tool::Eyedropper,
            _ => return None,
        })
    }
    /// Keeps going while the key is held.
    pub fn repeats(self) -> bool {
        matches!(
            self,
            Command::Undo | Command::Redo | Command::Smaller | Command::Larger | Command::ZoomIn | Command::ZoomOut
        )
    }
}

/// These come from the system as "copy" and "paste" and not as keys.
pub const FIXED: [(&str, &str); 3] = [("Cut", "Ctrl+X"), ("Copy", "Ctrl+C"), ("Paste", "Ctrl+V")];

pub fn parse(text: &str) -> Option<KeyboardShortcut> {
    let mut modifiers = Modifiers::NONE;
    let mut rest = text.trim();
    // The key can be the plus sign itself, so only known words are taken from the front.
    loop {
        let (word, new) = match rest.split_once('+') {
            Some((w, r)) if !w.is_empty() && !r.is_empty() => (w, r),
            _ => break,
        };
        modifiers = modifiers
            | match word {
                "Ctrl" => Modifiers::COMMAND,
                "Shift" => Modifiers::SHIFT,
                "Alt" => Modifiers::ALT,
                _ => return None,
            };
        rest = new;
    }
    Key::from_name(rest).map(|key| KeyboardShortcut::new(modifiers, key))
}

pub fn write(m: Modifiers, key: Key) -> String {
    let mut out = String::new();
    for (on, name) in [(m.command || m.ctrl, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
        if on {
            out += name;
        }
    }
    out + key.name()
}

#[derive(Default)]
pub struct Shortcuts {
    list: Vec<(Command, String, Option<KeyboardShortcut>)>,
}

impl Shortcuts {
    pub fn new(changed: &BTreeMap<String, String>) -> Self {
        let list = Command::ALL.iter().map(|c| {
            let text = changed.get(c.id()).map_or(c.default_keys(), String::as_str);
            (*c, text.to_owned(), parse(text))
        });
        Self { list: list.collect() }
    }
    pub fn text(&self, c: Command) -> &str {
        self.list.iter().find(|l| l.0 == c).map_or("", |l| &l.1)
    }
    pub fn find(&self, m: Modifiers, key: Key) -> Option<Command> {
        let same = |k: &KeyboardShortcut| {
            let wants = k.modifiers;
            k.logical_key == key && (wants.command, wants.shift, wants.alt) == (m.command || m.ctrl, m.shift, m.alt)
        };
        self.list.iter().find(|l| l.2.as_ref().is_some_and(same)).map(|l| l.0)
    }
    /// The other command that already uses these keys.
    pub fn taken(&self, by: Command, text: &str) -> Option<&'static str> {
        let fixed = FIXED.iter().find(|f| f.1 == text).map(|f| f.0);
        fixed
            .or_else(|| self.list.iter().find(|l| l.0 != by && l.2.is_some() && l.2 == parse(text)).map(|l| l.0.name()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_shortcuts_are_valid_and_unique() {
        let all = Shortcuts::new(&BTreeMap::new());
        for c in Command::ALL {
            let text = c.default_keys();
            assert_eq!(parse(text).is_some(), !text.is_empty(), "{text}");
            if !text.is_empty() {
                assert_eq!(all.taken(*c, text), None, "{text}");
                let k = parse(text).unwrap();
                assert_eq!(all.find(k.modifiers, k.logical_key), Some(*c));
                assert_eq!(parse(&write(k.modifiers, k.logical_key)), Some(k), "{text}");
            }
        }
    }

    #[test]
    fn changed_shortcuts() {
        let all = Shortcuts::new(&BTreeMap::from([("Undo".into(), "F5".into()), ("Redo".into(), "nonsense".into())]));
        assert_eq!(all.find(Modifiers::NONE, Key::F5), Some(Command::Undo));
        assert_eq!(all.find(Modifiers::CTRL, Key::Z), None);
        assert_eq!(all.taken(Command::Brush, "F5"), Some("Undo"));
        assert_eq!(all.taken(Command::Brush, "Ctrl+V"), Some("Paste"));
    }
}
