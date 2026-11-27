//! Observed TOPS0102 vendor input protocol; see docs/sliders.md.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slider {
    Volume,
    Brightness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SliderEvent {
    pub slider: Slider,
    pub direction: Direction,
}

/// Accept only the exact report shape observed on this hardware.
/// Down is inferred from the bidirectional captures; Up was isolated and verified.
pub fn decode(report: &[u8]) -> Option<SliderEvent> {
    if report.len() != 31 || report[0] != 0x0e || report[3..].iter().any(|&b| b != 0) {
        return None;
    }
    let slider = match report[1] {
        3 => Slider::Brightness,
        4 => Slider::Volume,
        _ => return None,
    };
    let direction = match report[2] {
        1 => Direction::Up,
        2 => Direction::Down,
        _ => return None,
    };
    Some(SliderEvent { slider, direction })
}

pub fn is_knuckle_report(report: &[u8]) -> bool {
    report.len() == 31
        && report.starts_with(&[0x0e, 0x06])
        && report[2..].iter().all(|&byte| byte == 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn captured_reports() {
        for (capture, expected) in [
            (include_str!("../../captures/01-volume.md"), 26),
            (include_str!("../../captures/02-brightness.md"), 9),
            (include_str!("../../captures/04-upward-retry.md"), 5),
        ] {
            let mut decoded = Vec::new();
            for line in capture.lines() {
                let Some((_, rest)) = line.split_once("us /dev/hidraw1 ") else {
                    continue;
                };
                let hex = rest.split(" | ").next().unwrap();
                let bytes: Vec<u8> = hex
                    .split_whitespace()
                    .map(|s| u8::from_str_radix(s, 16).unwrap())
                    .collect();
                if let Some(event) = decode(&bytes) {
                    decoded.push(event);
                }
            }
            assert_eq!(decoded.len(), expected);
            if expected == 5 {
                assert!(decoded.iter().all(|e| e.direction == Direction::Up));
                assert_eq!(
                    decoded
                        .iter()
                        .filter(|e| e.slider == Slider::Brightness)
                        .count(),
                    2
                );
                assert_eq!(
                    decoded
                        .iter()
                        .filter(|e| e.slider == Slider::Volume)
                        .count(),
                    3
                );
            }
        }
    }
    #[test]
    fn rejects_unknown_and_truncated_reports() {
        assert_eq!(decode(&[]), None);
        assert_eq!(decode(&[14, 3, 1]), None);
        let mut report = [0; 31];
        report[..3].copy_from_slice(&[14, 3, 1]);
        assert!(decode(&report).is_some());
        report[30] = 1;
        assert_eq!(decode(&report), None);
        report[30] = 0;
        report[2] = 3;
        assert_eq!(decode(&report), None);
    }

    #[test]
    fn matches_only_the_observed_knuckle_report() {
        let mut report = [0; 31];
        report[..2].copy_from_slice(&[0x0e, 0x06]);
        assert!(is_knuckle_report(&report));
        assert!(!is_knuckle_report(&report[..30]));
        report[2] = 1;
        assert!(!is_knuckle_report(&report));
        report[2] = 0;
        report[30] = 1;
        assert!(!is_knuckle_report(&report));
        report[30] = 0;
        report[1] = 3;
        report[2] = 1;
        assert!(!is_knuckle_report(&report));
        assert!(decode(&report).is_some());
    }
}
