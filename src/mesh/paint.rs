//! Pintura por triângulo do Bambu Studio / OrcaSlicer (atributo `paint_color`).
//!
//! Cada triângulo pintado guarda uma árvore: ou é uma folha de um filamento só, ou é
//! dividido em 2, 3 ou 4 filhos (pontos médios das arestas), recursivamente. A árvore é
//! gravada em hexadecimal, um dígito por nó, lida do fim para o começo.

/// Canto de um subtriângulo, em coordenadas baricêntricas do triângulo original.
pub type Corner = [f32; 3];

const MAX_DEPTH: u32 = 24;

/// Folhas da árvore: cantos e filamento (0 = o da peça). `None` se o texto for inválido.
pub fn decode(text: &str) -> Option<Vec<([Corner; 3], u32)>> {
    let mut nibbles = text.bytes().rev().map(|b| (b as char).to_digit(16));
    let mut out = Vec::new();
    let whole = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    node(&mut nibbles, whole, 0, &mut out)?;
    Some(out)
}

fn node(
    nibbles: &mut impl Iterator<Item = Option<u32>>,
    corners: [Corner; 3],
    depth: u32,
    out: &mut Vec<([Corner; 3], u32)>,
) -> Option<()> {
    let code = nibbles.next()??;
    let (sides, high) = (code & 0b11, code >> 2);
    if sides == 0 {
        let mut state = high;
        if high == 3 {
            // Filamentos a partir do 3 continuam nos dígitos seguintes (F = mais 15).
            loop {
                let more = nibbles.next()??;
                state += more;
                if more != 15 {
                    break;
                }
            }
        }
        out.push((corners, state));
        return Some(());
    }
    if depth >= MAX_DEPTH || high > 2 {
        return None;
    }
    // `high` diz por qual canto começar.
    let [a, b, c] = [0, 1, 2].map(|k| corners[(high as usize + k) % 3]);
    let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
    let children: &[[Corner; 3]] = match sides {
        1 => &[[a, b, bc], [bc, c, a]],
        2 => &[[a, ab, ca], [ab, b, ca], [b, c, ca]],
        _ => &[[a, ab, ca], [ab, b, bc], [bc, c, ca], [ab, bc, ca]],
    };
    // Os filhos são gravados na ordem inversa.
    for child in children.iter().rev() {
        node(nibbles, *child, depth + 1, out)?;
    }
    Some(())
}

fn mid(a: Corner, b: Corner) -> Corner {
    [0, 1, 2].map(|k| (a[k] + b[k]) / 2.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(t: &[Corner; 3]) -> f32 {
        // Fração da área do triângulo original (com sinal: a orientação deve se manter).
        let [a, b, c] = t.map(glam::Vec3::from);
        a.dot(b.cross(c))
    }

    fn states(text: &str) -> Vec<u32> {
        decode(text).unwrap().iter().map(|l| l.1).collect()
    }

    #[test]
    fn whole_triangle_states() {
        assert_eq!(states("4"), [1]);
        assert_eq!(states("8"), [2]);
        assert_eq!(states("0C"), [3]);
        assert_eq!(states("1C"), [4]);
        assert_eq!(states("0FC"), [18]);
    }

    #[test]
    fn splits_cover_the_triangle() {
        for (text, n) in [("841", 2), ("0842", 3), ("08483", 4), ("080848383", 7), ("845", 2), ("084A", 3)] {
            let leaves = decode(text).unwrap();
            assert_eq!(leaves.len(), n, "{text}");
            assert!(leaves.iter().all(|l| area(&l.0) > 0.0), "{text}");
            let total: f32 = leaves.iter().map(|l| area(&l.0)).sum();
            assert!((total - 1.0).abs() < 1e-5, "{text}: {total}");
        }
    }

    #[test]
    fn rejects_garbage() {
        assert!(decode("").is_none());
        assert!(decode("3").is_none());
        assert!(decode("xyz").is_none());
    }
}
