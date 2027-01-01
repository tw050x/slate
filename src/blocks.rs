//! Block elements (U+2580 to U+259F), drawn as exact rectangles because fonts leave gaps
//! between them.

/// Left, top, right and bottom edges as fractions of the cell.
type Edges = [f32; 4];

/// The rectangles that make up `c` and their opacity, or `None` if it isn't a block element.
pub fn block(c: char) -> Option<(Vec<Edges>, f32)> {
    const TOP_LEFT: Edges = [0.0, 0.0, 0.5, 0.5];
    const TOP_RIGHT: Edges = [0.5, 0.0, 1.0, 0.5];
    const BOTTOM_LEFT: Edges = [0.0, 0.5, 0.5, 1.0];
    const BOTTOM_RIGHT: Edges = [0.5, 0.5, 1.0, 1.0];
    const FULL: Edges = [0.0, 0.0, 1.0, 1.0];

    let eighths = |from: char| (c as u32 - from as u32) as f32 / 8.0;
    let solid = |edges: &[Edges]| Some((edges.to_vec(), 1.0));
    match c {
        '▀' => solid(&[[0.0, 0.0, 1.0, 0.5]]),
        '▁'..='█' => solid(&[[0.0, 1.0 - eighths('▀'), 1.0, 1.0]]),
        '▉'..='▏' => solid(&[[0.0, 0.0, 1.0 - eighths('█'), 1.0]]),
        '▐' => solid(&[[0.5, 0.0, 1.0, 1.0]]),
        '░' => Some((vec![FULL], 0.25)),
        '▒' => Some((vec![FULL], 0.5)),
        '▓' => Some((vec![FULL], 0.75)),
        '▔' => solid(&[[0.0, 0.0, 1.0, 0.125]]),
        '▕' => solid(&[[0.875, 0.0, 1.0, 1.0]]),
        '▖' => solid(&[BOTTOM_LEFT]),
        '▗' => solid(&[BOTTOM_RIGHT]),
        '▘' => solid(&[TOP_LEFT]),
        '▙' => solid(&[TOP_LEFT, BOTTOM_LEFT, BOTTOM_RIGHT]),
        '▚' => solid(&[TOP_LEFT, BOTTOM_RIGHT]),
        '▛' => solid(&[TOP_LEFT, TOP_RIGHT, BOTTOM_LEFT]),
        '▜' => solid(&[TOP_LEFT, TOP_RIGHT, BOTTOM_RIGHT]),
        '▝' => solid(&[TOP_RIGHT]),
        '▞' => solid(&[TOP_RIGHT, BOTTOM_LEFT]),
        '▟' => solid(&[TOP_RIGHT, BOTTOM_LEFT, BOTTOM_RIGHT]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn covers_exactly_the_block_range() {
        for c in '\u{2580}'..='\u{259f}' {
            assert!(block(c).is_some(), "{c}");
        }
        assert!(block('\u{257f}').is_none());
        assert!(block('\u{25a0}').is_none());
    }

    #[test]
    fn partial_blocks() {
        assert_eq!(block('▄').unwrap().0, [[0.0, 0.5, 1.0, 1.0]]);
        assert_eq!(block('█').unwrap().0, [[0.0, 0.0, 1.0, 1.0]]);
        assert_eq!(block('▌').unwrap().0, [[0.0, 0.0, 0.5, 1.0]]);
        assert_eq!(block('▏').unwrap().0, [[0.0, 0.0, 0.125, 1.0]]);
    }
}
