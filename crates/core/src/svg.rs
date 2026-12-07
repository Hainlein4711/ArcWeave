use crate::error::CoreError;

const BEZIER_STEPS: usize = 12;

/// Parses an SVG path `d` attribute (`M/m`, `L/l`, `H/h`, `V/v`, `Q/q`, `C/c`, `Z/z`)
/// into a 3D XY-plane polyline (`z = 0.0`), scaled by `scale_mm_per_unit`.
pub fn parse_svg_path_d(d: &str, scale_mm_per_unit: f64) -> Result<Vec<[f64; 3]>, CoreError> {
    if !scale_mm_per_unit.is_finite() || scale_mm_per_unit <= 0.0 {
        return Err(CoreError::InvalidParameter {
            field: "scale_mm_per_unit".to_string(),
            reason: "scale must be positive and finite".to_string(),
        });
    }

    let tokens = tokenize_svg_path(d);
    if tokens.is_empty() {
        return Err(CoreError::InvalidSpec("empty SVG path data".into()));
    }

    let mut points: Vec<[f64; 3]> = Vec::new();
    let mut cur = [0.0_f64, 0.0_f64];
    let mut subpath_start = [0.0_f64, 0.0_f64];
    let mut i = 0_usize;
    let mut current_cmd: Option<char> = None;

    while i < tokens.len() {
        match &tokens[i] {
            Token::Cmd(c) => {
                current_cmd = Some(*c);
                i += 1;
                if matches!(c, 'Z' | 'z') {
                    if (cur[0] - subpath_start[0]).abs() > 1e-6
                        || (cur[1] - subpath_start[1]).abs() > 1e-6
                    {
                        points.push([
                            subpath_start[0] * scale_mm_per_unit,
                            subpath_start[1] * scale_mm_per_unit,
                            0.0,
                        ]);
                    }
                    cur = subpath_start;
                    current_cmd = None;
                }
            }
            Token::Num(_) => {
                let Some(cmd) = current_cmd else {
                    return Err(CoreError::InvalidSpec(
                        "SVG path starts with numeric coordinate without command".into(),
                    ));
                };
                match cmd {
                    'M' | 'm' => {
                        let x = next_num(&tokens, &mut i)?;
                        let y = next_num(&tokens, &mut i)?;
                        cur = if cmd == 'm' {
                            [cur[0] + x, cur[1] + y]
                        } else {
                            [x, y]
                        };
                        subpath_start = cur;
                        points.push([cur[0] * scale_mm_per_unit, cur[1] * scale_mm_per_unit, 0.0]);
                        // Subsequent implicit pairs after M/m are treated as L/l per SVG spec.
                        current_cmd = Some(if cmd == 'm' { 'l' } else { 'L' });
                    }
                    'L' | 'l' => {
                        let x = next_num(&tokens, &mut i)?;
                        let y = next_num(&tokens, &mut i)?;
                        cur = if cmd == 'l' {
                            [cur[0] + x, cur[1] + y]
                        } else {
                            [x, y]
                        };
                        points.push([cur[0] * scale_mm_per_unit, cur[1] * scale_mm_per_unit, 0.0]);
                    }
                    'H' | 'h' => {
                        let x = next_num(&tokens, &mut i)?;
                        cur[0] = if cmd == 'h' { cur[0] + x } else { x };
                        points.push([cur[0] * scale_mm_per_unit, cur[1] * scale_mm_per_unit, 0.0]);
                    }
                    'V' | 'v' => {
                        let y = next_num(&tokens, &mut i)?;
                        cur[1] = if cmd == 'v' { cur[1] + y } else { y };
                        points.push([cur[0] * scale_mm_per_unit, cur[1] * scale_mm_per_unit, 0.0]);
                    }
                    'Q' | 'q' => {
                        let cx = next_num(&tokens, &mut i)?;
                        let cy = next_num(&tokens, &mut i)?;
                        let x = next_num(&tokens, &mut i)?;
                        let y = next_num(&tokens, &mut i)?;
                        let (p1, p2) = if cmd == 'q' {
                            ([cur[0] + cx, cur[1] + cy], [cur[0] + x, cur[1] + y])
                        } else {
                            ([cx, cy], [x, y])
                        };
                        for step in 1..=BEZIER_STEPS {
                            let t = step as f64 / BEZIER_STEPS as f64;
                            let mt = 1.0 - t;
                            let px = mt * mt * cur[0] + 2.0 * mt * t * p1[0] + t * t * p2[0];
                            let py = mt * mt * cur[1] + 2.0 * mt * t * p1[1] + t * t * p2[1];
                            points.push([px * scale_mm_per_unit, py * scale_mm_per_unit, 0.0]);
                        }
                        cur = p2;
                    }
                    'C' | 'c' => {
                        let c1x = next_num(&tokens, &mut i)?;
                        let c1y = next_num(&tokens, &mut i)?;
                        let c2x = next_num(&tokens, &mut i)?;
                        let c2y = next_num(&tokens, &mut i)?;
                        let x = next_num(&tokens, &mut i)?;
                        let y = next_num(&tokens, &mut i)?;
                        let (p1, p2, p3) = if cmd == 'c' {
                            (
                                [cur[0] + c1x, cur[1] + c1y],
                                [cur[0] + c2x, cur[1] + c2y],
                                [cur[0] + x, cur[1] + y],
                            )
                        } else {
                            ([c1x, c1y], [c2x, c2y], [x, y])
                        };
                        for step in 1..=BEZIER_STEPS {
                            let t = step as f64 / BEZIER_STEPS as f64;
                            let mt = 1.0 - t;
                            let px = mt * mt * mt * cur[0]
                                + 3.0 * mt * mt * t * p1[0]
                                + 3.0 * mt * t * t * p2[0]
                                + t * t * t * p3[0];
                            let py = mt * mt * mt * cur[1]
                                + 3.0 * mt * mt * t * p1[1]
                                + 3.0 * mt * t * t * p2[1]
                                + t * t * t * p3[1];
                            points.push([px * scale_mm_per_unit, py * scale_mm_per_unit, 0.0]);
                        }
                        cur = p3;
                    }
                    unsupported => {
                        return Err(CoreError::InvalidSpec(format!(
                            "unsupported SVG path command '{unsupported}'"
                        )));
                    }
                }
            }
        }
    }

    if points.len() < 3 {
        return Err(CoreError::InvalidSpec(
            "SVG path produced fewer than 3 outline points".into(),
        ));
    }

    Ok(points)
}

#[derive(Debug)]
enum Token {
    Cmd(char),
    Num(f64),
}

fn next_num(tokens: &[Token], idx: &mut usize) -> Result<f64, CoreError> {
    let Some(Token::Num(v)) = tokens.get(*idx) else {
        return Err(CoreError::InvalidSpec(
            "unexpected end or non-numeric token in SVG path".into(),
        ));
    };
    *idx += 1;
    if !v.is_finite() {
        return Err(CoreError::InvalidSpec("non-finite number in SVG path".into()));
    }
    Ok(*v)
}

fn tokenize_svg_path(d: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let bytes = d.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        let ch = bytes[i] as char;
        if ch.is_ascii_whitespace() || ch == ',' {
            i += 1;
            continue;
        }
        if ch.is_ascii_alphabetic() {
            out.push(Token::Cmd(ch));
            i += 1;
            continue;
        }
        // Parse number (handles optional sign, decimal point, and scientific notation)
        let start = i;
        if matches!(bytes[i] as char, '+' | '-') {
            i += 1;
        }
        let mut seen_dot = false;
        while i < bytes.len() {
            let c = bytes[i] as char;
            if c.is_ascii_digit() {
                i += 1;
            } else if c == '.' && !seen_dot {
                seen_dot = true;
                i += 1;
            } else if matches!(c, 'e' | 'E') {
                i += 1;
                if i < bytes.len() && matches!(bytes[i] as char, '+' | '-') {
                    i += 1;
                }
            } else {
                break;
            }
        }
        if let Ok(v) = d[start..i].parse::<f64>() {
            out.push(Token::Num(v));
        } else {
            i = start + 1;
        }
    }

    out
}
