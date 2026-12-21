//! Nelder–Mead in unconstrained coordinates. Each sine maps smoothly
//! into the corresponding closed interval, including both endpoints.
use std::cmp::Ordering;

#[derive(Clone)]
struct Vertex {
    u: Vec<f64>,
    score: f64,
}
impl Vertex {
    fn order(&self, rhs: &Self) -> Ordering {
        self.score.total_cmp(&rhs.score)
    }
}

pub fn refine(seed: &[f64], max_evals: usize, mut score: impl FnMut(&[f64]) -> Option<f64>) {
    let n = seed.len();
    if n == 0 {
        return;
    }
    let mut remaining = max_evals;
    let mut evaluate = |u: Vec<f64>| {
        remaining = remaining.checked_sub(1)?;
        let normalized: Vec<_> = u.iter().map(|a| 0.5 + 0.5 * a.sin()).collect();
        let score = score(&normalized)?;
        Some(Vertex { u, score })
    };
    let Some(base) = evaluate(
        seed.iter()
            .map(|v| (2. * v - 1.).clamp(-1., 1.).asin())
            .collect(),
    ) else {
        return;
    };
    let mut simplex = vec![base];
    for restart in 0..=3 {
        simplex.truncate(1);
        for j in 0..n {
            let mut u = simplex[0].u.clone();
            let step = if restart == 0 { 0.20 } else { 0.02 };
            let x = 0.5 + 0.5 * u[j].sin();
            u[j] = (2. * (x + if x > 0.8 { -step } else { step }) - 1.)
                .clamp(-1., 1.)
                .asin();
            let Some(vertex) = evaluate(u) else { return };
            simplex.push(vertex);
        }
        let mut last = f64::INFINITY;
        let mut stale = 0;
        loop {
            simplex.sort_by(Vertex::order);
            let best = &simplex[0];
            let worst = &simplex[n];
            if worst.score - best.score < 1e-10
                && simplex[1..].iter().all(|v| {
                    v.u.iter()
                        .zip(&best.u)
                        .map(|(x, y)| (x - y).powi(2))
                        .sum::<f64>()
                        < 1e-12
                })
            {
                return;
            }
            if best.score < last - 1e-10 {
                last = best.score;
                stale = 0
            } else {
                stale += 1
            }
            if stale >= 50 {
                break;
            }
            let center: Vec<_> = (0..n)
                .map(|i| simplex[..n].iter().map(|v| v.u[i]).sum::<f64>() / n as f64)
                .collect();
            let mut trial = |factor: f64| {
                evaluate(
                    center
                        .iter()
                        .zip(&worst.u)
                        .map(|(c, w)| c + factor * (c - w))
                        .collect(),
                )
            };
            let Some(reflected) = trial(1.) else { return };
            if reflected.score < best.score {
                let Some(expanded) = trial(2.) else { return };
                simplex[n] = if expanded.score < reflected.score {
                    expanded
                } else {
                    reflected
                };
            } else if reflected.score < simplex[n - 1].score {
                simplex[n] = reflected;
            } else {
                let outside = reflected.score < worst.score;
                let Some(contracted) = trial(if outside { 0.5 } else { -0.5 }) else {
                    return;
                };
                if contracted.score < reflected.score.min(worst.score) {
                    simplex[n] = contracted;
                } else {
                    let (first, others) = simplex.split_at_mut(1);
                    for v in others {
                        let Some(shrunk) = evaluate(
                            v.u.iter()
                                .zip(&first[0].u)
                                .map(|(a, b)| (a + b) * 0.5)
                                .collect(),
                        ) else {
                            return;
                        };
                        *v = shrunk;
                    }
                }
            }
        }
    }
}
