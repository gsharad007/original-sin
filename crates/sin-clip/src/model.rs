//! The transformer both halves of CLIP are built from, and the two halves.

use std::ops::Range;

use ndarray::{Array1, Array2, ArrayView2, ArrayViewMut2, Axis, Slice};

use crate::Error;
use crate::weights::Weights;
use sin_cast::SaturatingFrom;

/// Layer normalisation, as CLIP was trained with.
struct Norm {
    scale: Array1<f32>,
    shift: Array1<f32>,
}

impl Norm {
    fn load(weights: &mut Weights, name: &str) -> Result<Self, Error> {
        Ok(Self {
            scale: weights.vector(&format!("{name}.weight"))?,
            shift: weights.vector(&format!("{name}.bias"))?,
        })
    }

    fn apply(&self, x: &Array2<f32>) -> Array2<f32> {
        let mut out = x.clone();
        for mut row in out.rows_mut() {
            let mean = row.mean().unwrap_or(0.0);
            row -= mean;
            let spread = (row.mapv(|v| v * v).mean().unwrap_or(0.0) + 1e-5).sqrt();
            row /= spread;
            row *= &self.scale;
            row += &self.shift;
        }
        out
    }
}

/// A linear layer as `PyTorch` keeps it: weights by output, then input.
struct Linear {
    weight: Array2<f32>,
    bias: Array1<f32>,
}

impl Linear {
    fn load(weights: &mut Weights, name: &str, weight: &str, bias: &str) -> Result<Self, Error> {
        Ok(Self {
            weight: weights.matrix(&format!("{name}.{weight}"))?,
            bias: weights.vector(&format!("{name}.{bias}"))?,
        })
    }

    fn apply(&self, x: &Array2<f32>) -> Array2<f32> {
        x.dot(&self.weight.t()) + &self.bias
    }
}

struct Block {
    before_attention: Norm,
    qkv: Linear,
    attended: Linear,
    before_mlp: Norm,
    grow: Linear,
    shrink: Linear,
}

impl Block {
    fn load(weights: &mut Weights, name: &str) -> Result<Self, Error> {
        Ok(Self {
            before_attention: Norm::load(weights, &format!("{name}.ln_1"))?,
            qkv: Linear::load(weights, &format!("{name}.attn"), "in_proj_weight", "in_proj_bias")?,
            attended: Linear::load(weights, &format!("{name}.attn.out_proj"), "weight", "bias")?,
            before_mlp: Norm::load(weights, &format!("{name}.ln_2"))?,
            grow: Linear::load(weights, &format!("{name}.mlp.c_fc"), "weight", "bias")?,
            shrink: Linear::load(weights, &format!("{name}.mlp.c_proj"), "weight", "bias")?,
        })
    }
}

/// How a transformer's sequences are laid out in its input.
#[derive(Clone, Copy)]
pub(crate) struct Shape {
    /// Rows in each sequence; the input holds sequences one after another.
    pub(crate) length: usize,
    /// Whether each row sees only those before it, as text does.
    pub(crate) causal: bool,
}

pub(crate) struct Transformer {
    blocks: Vec<Block>,
    heads: usize,
}

impl Transformer {
    pub(crate) fn load(weights: &mut Weights, name: &str, heads: usize) -> Result<Self, Error> {
        let blocks = (0..)
            .map_while(|at| {
                let block = format!("{name}.resblocks.{at}");
                weights.has(&format!("{block}.ln_1.weight")).then(|| Block::load(weights, &block))
            })
            .collect::<Result<Vec<_>, _>>()?;
        if blocks.is_empty() {
            return Err(Error(format!("the model file has no {name}")));
        }
        Ok(Self { blocks, heads })
    }

    pub(crate) fn apply(&self, mut x: Array2<f32>, shape: Shape) -> Array2<f32> {
        for block in &self.blocks {
            let attended = self.attend(&block.qkv.apply(&block.before_attention.apply(&x)), shape);
            x += &block.attended.apply(&attended);
            let grown = block.grow.apply(&block.before_mlp.apply(&x)).mapv(quick_gelu);
            x += &block.shrink.apply(&grown);
        }
        x
    }

    /// Multi-head attention over each sequence, from queries, keys and
    /// values side by side.
    fn attend(&self, qkv: &Array2<f32>, shape: Shape) -> Array2<f32> {
        let width = qkv.ncols() / 3;
        let head = width / self.heads;
        let scale = 1.0 / f32::from(u16::try_from(head).unwrap_or(u16::MAX)).sqrt();
        let mut out = Array2::zeros((qkv.nrows(), width));
        let length = shape.length.max(1);
        for start in (0..qkv.nrows()).step_by(length) {
            let rows = start..(start + length).min(qkv.nrows());
            for h in 0..self.heads {
                let column = h * head;
                let part =
                    |from: usize| part(qkv, rows.clone(), from + column..from + column + head);
                let (q, k, v) = (part(0), part(width), part(2 * width));
                let mut scores = q.dot(&k.t()) * scale;
                softmax_rows(&mut scores, shape.causal);
                part_mut(&mut out, rows.clone(), column..column + head).assign(&scores.dot(&v));
            }
        }
        out
    }
}

/// The block of `x` in these rows and columns.
fn part(x: &Array2<f32>, rows: Range<usize>, columns: Range<usize>) -> ArrayView2<'_, f32> {
    x.view()
        .slice_axis_move(Axis(0), Slice::from(rows))
        .slice_axis_move(Axis(1), Slice::from(columns))
}

fn part_mut(
    x: &mut Array2<f32>,
    rows: Range<usize>,
    columns: Range<usize>,
) -> ArrayViewMut2<'_, f32> {
    x.view_mut()
        .slice_axis_move(Axis(0), Slice::from(rows))
        .slice_axis_move(Axis(1), Slice::from(columns))
}

fn softmax_rows(scores: &mut Array2<f32>, causal: bool) {
    for (i, mut row) in scores.axis_iter_mut(Axis(0)).enumerate() {
        let seen = if causal { i + 1 } else { row.len() };
        let top = row.iter().take(seen).copied().fold(f32::NEG_INFINITY, f32::max);
        let mut sum = 0.0;
        for (j, value) in row.iter_mut().enumerate() {
            *value = if j < seen { (*value - top).exp() } else { 0.0 };
            sum += *value;
        }
        row /= sum.max(f32::MIN_POSITIVE);
    }
}

/// The activation CLIP was trained with: x times sigmoid(1.702 x).
fn quick_gelu(x: f32) -> f32 {
    x / (1.0 + (-1.702 * x).exp())
}

/// The whole square root of a small number of squares.
fn root(n: usize) -> usize {
    (0..=n).take_while(|r| r * r <= n).last().unwrap_or(0)
}

/// Scales a vector to length one, so likeness is a plain dot product.
pub(crate) fn unit(mut v: Array1<f32>) -> Vec<f32> {
    let length = v.dot(&v).sqrt().max(f32::MIN_POSITIVE);
    v /= length;
    v.to_vec()
}

/// The picture half: a vision transformer over 32-pixel squares.
pub(crate) struct Vision {
    patch: Array2<f32>,
    class: Array1<f32>,
    position: Array2<f32>,
    before: Norm,
    transformer: Transformer,
    after: Norm,
    project: Array2<f32>,
    pub(crate) side: usize,
    patch_side: usize,
}

impl Vision {
    pub(crate) fn load(weights: &mut Weights) -> Result<Self, Error> {
        let patch = weights.rows("visual.conv1.weight")?;
        let patch_side = root(patch.ncols() / 3);
        let position = weights.matrix("visual.positional_embedding")?;
        let across = root(position.nrows().saturating_sub(1));
        let width = patch.nrows();
        Ok(Self {
            patch,
            class: weights.vector("visual.class_embedding")?,
            position,
            before: Norm::load(weights, "visual.ln_pre")?,
            transformer: Transformer::load(weights, "visual.transformer", width / 64)?,
            after: Norm::load(weights, "visual.ln_post")?,
            project: weights.matrix("visual.proj")?,
            side: across * patch_side,
            patch_side,
        })
    }

    /// One unit vector for each picture, given as red, green and blue
    /// planes of `side` by `side`.
    pub(crate) fn embed(&self, pictures: &[Vec<f32>]) -> Vec<Vec<f32>> {
        let tokens = self.position.nrows();
        let width = self.patch.nrows();
        let mut x = Array2::zeros((pictures.len() * tokens, width));
        for (n, planes) in pictures.iter().enumerate() {
            let patches = self.patches(planes).dot(&self.patch.t());
            let rows = n * tokens;
            x.row_mut(rows).assign(&self.class);
            part_mut(&mut x, rows + 1..rows + tokens, 0..width).assign(&patches);
            let mut rows = part_mut(&mut x, rows..rows + tokens, 0..width);
            rows += &self.position;
        }
        let x =
            self.transformer.apply(self.before.apply(&x), Shape { length: tokens, causal: false });
        let firsts =
            x.select(Axis(0), &(0..pictures.len()).map(|n| n * tokens).collect::<Vec<_>>());
        let projected = self.after.apply(&firsts).dot(&self.project);
        projected.rows().into_iter().map(|row| unit(row.to_owned())).collect()
    }

    /// The picture cut into squares, each flattened by colour, row and
    /// column, as the first layer's weights are.
    fn patches(&self, planes: &[f32]) -> Array2<f32> {
        let (side, square) = (self.side, self.patch_side);
        let across = side / square;
        Array2::from_shape_fn((across * across, 3 * square * square), |(patch, at)| {
            let (py, px) = (patch / across, patch % across);
            let (channel, inside) = (at / (square * square), at % (square * square));
            let (y, x) = (py * square + inside / square, px * square + inside % square);
            planes.get(channel * side * side + y * side + x).copied().unwrap_or(0.0)
        })
    }
}

/// The text half: a causal transformer over the description's tokens.
pub(crate) struct Text {
    tokens: Array2<f32>,
    position: Array2<f32>,
    transformer: Transformer,
    after: Norm,
    project: Array2<f32>,
}

impl Text {
    pub(crate) fn load(weights: &mut Weights) -> Result<Self, Error> {
        let tokens = weights.matrix("token_embedding.weight")?;
        let width = tokens.ncols();
        Ok(Self {
            tokens,
            position: weights.matrix("positional_embedding")?,
            transformer: Transformer::load(weights, "transformer", width / 64)?,
            after: Norm::load(weights, "ln_final")?,
            project: weights.matrix("text_projection")?,
        })
    }

    /// The unit vector for the tokens, start and end marks included. Each
    /// token sees only those before it, so the end mark, whose row stands
    /// for the whole text, is the last row worked out.
    pub(crate) fn embed(&self, tokens: &[u32]) -> Vec<f32> {
        let count = tokens.len().min(self.position.nrows());
        let ids: Vec<usize> = tokens
            .iter()
            .take(count)
            .map(|&t| usize::saturating_from(t).min(self.tokens.nrows() - 1))
            .collect();
        let width = self.position.ncols();
        let x = self.tokens.select(Axis(0), &ids) + part(&self.position, 0..count, 0..width);
        let x = self.transformer.apply(x, Shape { length: count, causal: true });
        let last = self.after.apply(&part(&x, count - 1..count, 0..width).to_owned());
        unit(last.row(0).dot(&self.project))
    }
}
