pub(crate) const SOCKET_PATH: &str = "/run/magicbookartd/camera.sock";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Facing {
    User,
    Lid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Event {
    Ejected,
    Stored,
    Attached(Facing),
}

impl Event {
    pub(crate) fn encode(self) -> u8 {
        match self {
            Self::Ejected => 1,
            Self::Stored => 2,
            Self::Attached(Facing::User) => 3,
            Self::Attached(Facing::Lid) => 4,
        }
    }

    pub(crate) fn decode(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::Ejected),
            2 => Some(Self::Stored),
            3 => Some(Self::Attached(Facing::User)),
            4 => Some(Self::Attached(Facing::Lid)),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_and_decodes_camera_events() {
        for (event, byte) in [
            (Event::Ejected, 1),
            (Event::Stored, 2),
            (Event::Attached(Facing::User), 3),
            (Event::Attached(Facing::Lid), 4),
        ] {
            assert_eq!(event.encode(), byte);
            assert_eq!(Event::decode(byte), Some(event));
        }
        assert_eq!(Event::decode(0), None);
    }
}
