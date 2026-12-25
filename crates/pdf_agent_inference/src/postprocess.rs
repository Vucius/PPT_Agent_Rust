use crate::types::detection_box::{DetectionBox, DetectionLabel};
use crate::types::layout_box::{layout_class_name, LayoutBox};
use crate::types::recognition_result::{CharBox, RecognitionResult};
use pdf_agent_core::schema::bbox::BBox;
use std::collections::VecDeque;

/// Computes intersection area between two bounding boxes.
#[allow(clippy::too_many_arguments)]
pub fn intersection_area(x0_a: f64, y0_a: f64, x1_a: f64, y1_a: f64, x0_b: f64, y0_b: f64, x1_b: f64, y1_b: f64) -> f64 {
    let ix0 = x0_a.max(x0_b);
    let iy0 = y0_a.max(y0_b);
    let ix1 = x1_a.min(x1_b);
    let iy1 = y1_a.min(y1_b);
    if ix1 > ix0 && iy1 > iy0 {
        (ix1 - ix0) * (iy1 - iy0)
    } else {
        0.0
    }
}

/// Computes Intersection-over-Union (IoU) and containment ratio `inter / min(area_a, area_b)`.
#[allow(clippy::too_many_arguments)]
pub fn box_iou_and_containment(
    ax0: f64,
    ay0: f64,
    ax1: f64,
    ay1: f64,
    bx0: f64,
    by0: f64,
    bx1: f64,
    by1: f64,
) -> (f64, f64) {
    let inter = intersection_area(ax0, ay0, ax1, ay1, bx0, by0, bx1, by1);
    if inter <= 0.0 {
        return (0.0, 0.0);
    }
    let area_a = ((ax1 - ax0).max(0.0)) * ((ay1 - ay0).max(0.0));
    let area_b = ((bx1 - bx0).max(0.0)) * ((by1 - by0).max(0.0));
    let union = area_a + area_b - inter;
    let iou = if union > 0.0 { inter / union } else { 0.0 };
    let min_area = area_a.min(area_b);
    let containment = if min_area > 0.0 { inter / min_area } else { 0.0 };
    (iou, containment)
}

/// Non-Maximum Suppression + containment deduplication for layout bounding boxes.
pub fn nms_layout_boxes(
    mut boxes: Vec<LayoutBox>,
    iou_threshold: f64,
    containment_threshold: f64,
) -> Vec<LayoutBox> {
    boxes.retain(|b| b.x1 > b.x0 + 1.0 && b.y1 > b.y0 + 1.0 && b.confidence > 0.0);
    boxes.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut kept: Vec<LayoutBox> = Vec::with_capacity(boxes.len());
    for candidate in boxes {
        let mut suppressed = false;
        for existing in &kept {
            let (iou, containment) = box_iou_and_containment(
                candidate.x0,
                candidate.y0,
                candidate.x1,
                candidate.y1,
                existing.x0,
                existing.y0,
                existing.x1,
                existing.y1,
            );
            let same_class = candidate.class_id == existing.class_id;
            if iou >= iou_threshold || (same_class && containment >= containment_threshold) {
                suppressed = true;
                break;
            }
        }
        if !suppressed {
            kept.push(candidate);
        }
    }

    // Sort top-to-bottom, then left-to-right for deterministic reading order.
    kept.sort_by(|a, b| {
        let y_diff = (a.y0 - b.y0).abs();
        if y_diff < 8.0 {
            a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal)
        } else {
            a.y0.partial_cmp(&b.y0).unwrap_or(std::cmp::Ordering::Equal)
        }
    });

    kept
}

/// Non-Maximum Suppression for detected OCR text-line boxes.
pub fn nms_detection_boxes(mut boxes: Vec<DetectionBox>, iou_threshold: f64) -> Vec<DetectionBox> {
    boxes.retain(|b| b.x1 > b.x0 + 2.0 && b.y1 > b.y0 + 2.0);
    boxes.sort_by(|a, b| {
        b.confidence
            .partial_cmp(&a.confidence)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    let mut kept: Vec<DetectionBox> = Vec::with_capacity(boxes.len());
    for cand in boxes {
        let suppressed = kept.iter().any(|ex| {
            let (iou, containment) = box_iou_and_containment(
                cand.x0, cand.y0, cand.x1, cand.y1, ex.x0, ex.y0, ex.x1, ex.y1,
            );
            iou >= iou_threshold || containment >= 0.85
        });
        if !suppressed {
            kept.push(cand);
        }
    }

    kept.sort_by(|a, b| {
        let line_h = ((a.y1 - a.y0) + (b.y1 - b.y0)) * 0.25;
        if (a.y0 - b.y0).abs() <= line_h.max(4.0) {
            a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal)
        } else {
            a.y0.partial_cmp(&b.y0).unwrap_or(std::cmp::Ordering::Equal)
        }
    });

    kept
}

/// Parses object-detection style ONNX outputs (e.g., PP-DocLayout / RT-DETR / PicoDet / DocLayout-YOLO).
/// Supports:
/// - `[N, 6]` or `[1, N, 6]` rows (`[cls, score, x0, y0, x1, y1]` or `[x0, y0, x1, y1, score, cls]`)
/// - `[1, N, 4 + C]` or `[1, 4 + C, N]` (`[cx, cy, w, h, class_scores...]`)
pub fn extract_layout_boxes_from_detector(
    data: &[f32],
    shape: &[i64],
    page_w: f64,
    page_h: f64,
    input_w: f64,
    input_h: f64,
    score_threshold: f32,
) -> Vec<LayoutBox> {
    let mut raw_boxes = Vec::new();
    if page_w <= 0.0 || page_h <= 0.0 || input_w <= 0.0 || input_h <= 0.0 {
        return raw_boxes;
    }

    let is_six_col = (shape.len() == 2 && shape[1] == 6)
        || (shape.len() == 3 && shape[0] == 1 && shape[2] == 6);

    if is_six_col {
        let num_rows = if shape.len() == 2 {
            shape[0].max(0) as usize
        } else {
            shape[1].max(0) as usize
        };

        for i in 0..num_rows {
            let base = i * 6;
            if base + 6 > data.len() {
                break;
            }
            let row = &data[base..base + 6];
            if let Some(lb) = parse_six_col_detection(row, page_w, page_h, input_w, input_h, score_threshold) {
                raw_boxes.push(lb);
            }
        }
        return nms_layout_boxes(raw_boxes, 0.45, 0.85);
    }

    // Handle YOLO-style `[1, 4 + C, N]` or `[1, N, 4 + C]`
    if shape.len() == 3 && shape[0] == 1 {
        let d1 = shape[1].max(0) as usize;
        let d2 = shape[2].max(0) as usize;
        if d1 > 4 && d2 > d1 {
            // `[1, 4 + C, N]`
            let num_classes = d1 - 4;
            let num_anchors = d2;
            for a in 0..num_anchors {
                if (3 * num_anchors + a) >= data.len() {
                    break;
                }
                let cx = data[a] as f64;
                let cy = data[num_anchors + a] as f64;
                let bw = data[2 * num_anchors + a] as f64;
                let bh = data[3 * num_anchors + a] as f64;

                let mut best_c = 0usize;
                let mut best_score = 0.0f32;
                for c in 0..num_classes {
                    let idx = (4 + c) * num_anchors + a;
                    if idx < data.len() && data[idx] > best_score {
                        best_score = data[idx];
                        best_c = c;
                    }
                }
                if best_score >= score_threshold {
                    if let Some(lb) = scale_xywh_box(cx, cy, bw, bh, best_c, best_score, page_w, page_h, input_w, input_h) {
                        raw_boxes.push(lb);
                    }
                }
            }
        } else if d2 > 4 {
            // `[1, N, 4 + C]`
            let num_anchors = d1;
            let stride = d2;
            let num_classes = stride - 4;
            for a in 0..num_anchors {
                let base = a * stride;
                if base + stride > data.len() {
                    break;
                }
                let cx = data[base] as f64;
                let cy = data[base + 1] as f64;
                let bw = data[base + 2] as f64;
                let bh = data[base + 3] as f64;

                let mut best_c = 0usize;
                let mut best_score = 0.0f32;
                for c in 0..num_classes {
                    let sc = data[base + 4 + c];
                    if sc > best_score {
                        best_score = sc;
                        best_c = c;
                    }
                }
                if best_score >= score_threshold {
                    if let Some(lb) = scale_xywh_box(cx, cy, bw, bh, best_c, best_score, page_w, page_h, input_w, input_h) {
                        raw_boxes.push(lb);
                    }
                }
            }
        }
    }

    nms_layout_boxes(raw_boxes, 0.45, 0.85)
}

fn parse_six_col_detection(
    row: &[f32],
    page_w: f64,
    page_h: f64,
    input_w: f64,
    input_h: f64,
    score_threshold: f32,
) -> Option<LayoutBox> {
    // Distinguish PP-DocLayout `[class_id, score, x0, y0, x1, y1]`
    // vs YOLO-NMS `[x0, y0, x1, y1, score, class_id]`.
    let pp_format = row[0] >= 0.0
        && (row[0] - row[0].round()).abs() < 1e-4
        && row[1] >= 0.0
        && row[1] <= 1.0001
        && row[4] > row[2]
        && row[5] > row[3];

    let (class_id, score, raw_x0, raw_y0, raw_x1, raw_y1) = if pp_format {
        (
            row[0].round() as usize,
            row[1],
            row[2] as f64,
            row[3] as f64,
            row[4] as f64,
            row[5] as f64,
        )
    } else if row[4] >= 0.0 && row[4] <= 1.0001 && row[5] >= 0.0 && row[2] > row[0] && row[3] > row[1] {
        (
            row[5].round() as usize,
            row[4],
            row[0] as f64,
            row[1] as f64,
            row[2] as f64,
            row[3] as f64,
        )
    } else {
        return None;
    };

    if score < score_threshold {
        return None;
    }

    // Normalized `[0..1]` vs input pixel `[0..input_w]` coordinates
    let normalized = raw_x1 <= 1.05 && raw_y1 <= 1.05;
    let (sx, sy) = if normalized {
        (page_w, page_h)
    } else {
        (page_w / input_w, page_h / input_h)
    };

    let x0 = (raw_x0 * sx).clamp(0.0, page_w);
    let y0 = (raw_y0 * sy).clamp(0.0, page_h);
    let x1 = (raw_x1 * sx).clamp(0.0, page_w);
    let y1 = (raw_y1 * sy).clamp(0.0, page_h);

    if x1 <= x0 + 2.0 || y1 <= y0 + 2.0 {
        return None;
    }

    Some(LayoutBox {
        x0,
        y0,
        x1,
        y1,
        class_id,
        class_name: layout_class_name(class_id, true).to_string(),
        confidence: score.clamp(0.0, 1.0),
    })
}

#[allow(clippy::too_many_arguments)]
fn scale_xywh_box(
    cx: f64,
    cy: f64,
    bw: f64,
    bh: f64,
    class_id: usize,
    score: f32,
    page_w: f64,
    page_h: f64,
    input_w: f64,
    input_h: f64,
) -> Option<LayoutBox> {
    if bw <= 0.0 || bh <= 0.0 {
        return None;
    }
    let normalized = cx <= 1.05 && cy <= 1.05 && bw <= 1.05 && bh <= 1.05;
    let (sx, sy) = if normalized {
        (page_w, page_h)
    } else {
        (page_w / input_w, page_h / input_h)
    };

    let x0 = ((cx - bw * 0.5) * sx).clamp(0.0, page_w);
    let y0 = ((cy - bh * 0.5) * sy).clamp(0.0, page_h);
    let x1 = ((cx + bw * 0.5) * sx).clamp(0.0, page_w);
    let y1 = ((cy + bh * 0.5) * sy).clamp(0.0, page_h);

    if x1 <= x0 + 2.0 || y1 <= y0 + 2.0 {
        return None;
    }

    Some(LayoutBox {
        x0,
        y0,
        x1,
        y1,
        class_id,
        class_name: layout_class_name(class_id, true).to_string(),
        confidence: score.clamp(0.0, 1.0),
    })
}

/// Connected-component extraction for semantic segmentation layout outputs `[1, C, H, W]`
/// (replaces the legacy 32x32 center-pixel grid sampler).
pub fn extract_layout_boxes_from_segmap(
    data: &[f32],
    num_classes: usize,
    out_h: usize,
    out_w: usize,
    page_w: f64,
    page_h: f64,
    score_threshold: f32,
) -> Vec<LayoutBox> {
    if num_classes <= 1 || out_h == 0 || out_w == 0 || data.len() < num_classes * out_h * out_w {
        return Vec::new();
    }

    let total = out_h * out_w;
    let mut labels = vec![0usize; total];
    let mut probs = vec![0.0f32; total];

    for y in 0..out_h {
        for x in 0..out_w {
            let hw = y * out_w + x;
            let mut max_logit = f32::NEG_INFINITY;
            let mut best_c = 0usize;
            for c in 0..num_classes {
                let v = data[c * total + hw];
                if v > max_logit {
                    max_logit = v;
                    best_c = c;
                }
            }
            if best_c > 0 {
                // Numerically stable softmax probability for the winning class
                let mut sum_exp = 0.0f32;
                for c in 0..num_classes {
                    sum_exp += (data[c * total + hw] - max_logit).exp();
                }
                let prob = if sum_exp > 0.0 { 1.0 / sum_exp } else { 0.0 };
                if prob >= score_threshold {
                    labels[hw] = best_c;
                    probs[hw] = prob;
                }
            }
        }
    }

    let min_pixels = ((total as f64 * 0.0008).ceil() as usize).max(6);
    let mut visited = vec![false; total];
    let mut queue = VecDeque::new();
    let mut boxes = Vec::new();

    for y in 0..out_h {
        for x in 0..out_w {
            let start = y * out_w + x;
            let cls = labels[start];
            if cls == 0 || visited[start] {
                continue;
            }

            visited[start] = true;
            queue.push_back((x, y));

            let mut min_x = x;
            let mut max_x = x;
            let mut min_y = y;
            let mut max_y = y;
            let mut sum_prob = 0.0f32;
            let mut count = 0usize;

            while let Some((cx, cy)) = queue.pop_front() {
                let idx = cy * out_w + cx;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                sum_prob += probs[idx];
                count += 1;

                let y_start = cy.saturating_sub(1);
                let y_end = (cy + 1).min(out_h - 1);
                let x_start = cx.saturating_sub(1);
                let x_end = (cx + 1).min(out_w - 1);

                for ny in y_start..=y_end {
                    for nx in x_start..=x_end {
                        let nidx = ny * out_w + nx;
                        if !visited[nidx] && labels[nidx] == cls {
                            visited[nidx] = true;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }

            if count >= min_pixels {
                let mean_conf = (sum_prob / count as f32).clamp(0.0, 1.0);
                let x0 = (min_x as f64 / out_w as f64) * page_w;
                let y0 = (min_y as f64 / out_h as f64) * page_h;
                let x1 = ((max_x + 1) as f64 / out_w as f64) * page_w;
                let y1 = ((max_y + 1) as f64 / out_h as f64) * page_h;

                boxes.push(LayoutBox {
                    x0,
                    y0,
                    x1,
                    y1,
                    class_id: cls,
                    class_name: layout_class_name(cls, false).to_string(),
                    confidence: mean_conf,
                });
            }
        }
    }

    let merged = merge_nearby_same_class_boxes(boxes, page_w * 0.015, page_h * 0.012);
    nms_layout_boxes(merged, 0.45, 0.85)
}

fn merge_nearby_same_class_boxes(mut boxes: Vec<LayoutBox>, gap_x: f64, gap_y: f64) -> Vec<LayoutBox> {
    let mut changed = true;
    while changed {
        changed = false;
        let mut i = 0;
        while i < boxes.len() {
            let mut j = i + 1;
            while j < boxes.len() {
                if boxes[i].class_id == boxes[j].class_id {
                    let horiz_close = boxes[i].x0 - gap_x <= boxes[j].x1 && boxes[i].x1 + gap_x >= boxes[j].x0;
                    let vert_close = boxes[i].y0 - gap_y <= boxes[j].y1 && boxes[i].y1 + gap_y >= boxes[j].y0;
                    if horiz_close && vert_close {
                        let a = &boxes[i];
                        let b = &boxes[j];
                        let merged = LayoutBox {
                            x0: a.x0.min(b.x0),
                            y0: a.y0.min(b.y0),
                            x1: a.x1.max(b.x1),
                            y1: a.y1.max(b.y1),
                            class_id: a.class_id,
                            class_name: a.class_name.clone(),
                            confidence: (a.confidence + b.confidence) * 0.5,
                        };
                        boxes[i] = merged;
                        boxes.remove(j);
                        changed = true;
                        continue;
                    }
                }
                j += 1;
            }
            i += 1;
        }
    }
    boxes
}

/// DBNet probability-map connected-component post-processing with perimeter/area unclip expansion.
#[allow(clippy::too_many_arguments)]
pub fn extract_text_boxes_from_prob_map(
    prob_map: &[f32],
    map_h: usize,
    map_w: usize,
    page_w: f64,
    page_h: f64,
    bin_threshold: f32,
    box_threshold: f32,
    unclip_ratio: f64,
) -> Vec<DetectionBox> {
    let total = map_h * map_w;
    if map_h == 0 || map_w == 0 || prob_map.len() < total || page_w <= 0.0 || page_h <= 0.0 {
        return Vec::new();
    }

    // Auto-detect whether map values are logits or `[0..1]` probabilities.
    let is_logits = prob_map
        .iter()
        .take(512)
        .any(|&v| v < -0.01 || v > 1.01);

    let prob_at = |idx: usize| -> f32 {
        let v = prob_map[idx];
        if is_logits {
            1.0 / (1.0 + (-v).exp())
        } else {
            v.clamp(0.0, 1.0)
        }
    };

    let mut visited = vec![false; total];
    let mut queue = VecDeque::new();
    let mut boxes = Vec::new();

    for y in 0..map_h {
        for x in 0..map_w {
            let start = y * map_w + x;
            if visited[start] || prob_at(start) < bin_threshold {
                continue;
            }

            visited[start] = true;
            queue.push_back((x, y));

            let mut min_x = x;
            let mut max_x = x;
            let mut min_y = y;
            let mut max_y = y;
            let mut sum_prob = 0.0f32;
            let mut count = 0usize;

            while let Some((cx, cy)) = queue.pop_front() {
                let idx = cy * map_w + cx;
                min_x = min_x.min(cx);
                max_x = max_x.max(cx);
                min_y = min_y.min(cy);
                max_y = max_y.max(cy);
                sum_prob += prob_at(idx);
                count += 1;

                let y_start = cy.saturating_sub(1);
                let y_end = (cy + 1).min(map_h - 1);
                let x_start = cx.saturating_sub(1);
                let x_end = (cx + 1).min(map_w - 1);

                for ny in y_start..=y_end {
                    for nx in x_start..=x_end {
                        let nidx = ny * map_w + nx;
                        if !visited[nidx] && prob_at(nidx) >= bin_threshold {
                            visited[nidx] = true;
                            queue.push_back((nx, ny));
                        }
                    }
                }
            }

            if count < 4 {
                continue;
            }

            let mean_score = sum_prob / count as f32;
            if mean_score < box_threshold {
                continue;
            }

            let bw = (max_x - min_x + 1) as f64;
            let bh = (max_y - min_y + 1) as f64;
            let perimeter = 2.0 * (bw + bh);
            let distance = if perimeter > 0.0 {
                (bw * bh * unclip_ratio) / perimeter
            } else {
                0.0
            };

            let scale_x = page_w / map_w as f64;
            let scale_y = page_h / map_h as f64;

            let x0 = ((min_x as f64 - distance) * scale_x).clamp(0.0, page_w);
            let y0 = ((min_y as f64 - distance) * scale_y).clamp(0.0, page_h);
            let x1 = (((max_x + 1) as f64 + distance) * scale_x).clamp(0.0, page_w);
            let y1 = (((max_y + 1) as f64 + distance) * scale_y).clamp(0.0, page_h);

            if x1 - x0 >= 3.0 && y1 - y0 >= 3.0 {
                boxes.push(DetectionBox {
                    x0,
                    y0,
                    x1,
                    y1,
                    confidence: mean_score.clamp(0.0, 1.0),
                    label: DetectionLabel::TextLine,
                });
            }
        }
    }

    nms_detection_boxes(boxes, 0.40)
}

/// Single-pass CTC greedy decoder for lightweight recognition models (`[1, T, V]`).
/// Index `0` is treated as the CTC blank token.
pub fn ctc_greedy_decode(
    data: &[f32],
    time_steps: usize,
    vocab_size: usize,
    dictionary: &[String],
    line_bbox: &BBox,
) -> RecognitionResult {
    if time_steps == 0 || vocab_size <= 1 || data.len() < time_steps * vocab_size {
        return RecognitionResult {
            text: String::new(),
            confidence: 0.0,
            char_boxes: Vec::new(),
        };
    }

    // Check whether model outputs already-normalized probabilities (`sum ~= 1.0`) or raw logits.
    let first_step = &data[0..vocab_size];
    let first_sum: f32 = first_step.iter().copied().sum();
    let already_prob = first_step.iter().all(|&v| (0.0..=1.001).contains(&v))
        && (first_sum - 1.0).abs() < 0.05;

    let mut prev_idx = 0usize;
    let mut chars = Vec::new();
    let mut confidences = Vec::new();
    let mut step_positions = Vec::new();

    for t in 0..time_steps {
        let slice = &data[t * vocab_size..(t + 1) * vocab_size];
        let mut best_idx = 0usize;
        let mut best_val = f32::NEG_INFINITY;
        for (i, &val) in slice.iter().enumerate() {
            if val > best_val {
                best_val = val;
                best_idx = i;
            }
        }

        if best_idx != 0 && best_idx != prev_idx {
            let prob = if already_prob {
                best_val.clamp(0.0, 1.0)
            } else {
                let mut sum_exp = 0.0f32;
                for &v in slice {
                    sum_exp += (v - best_val).exp();
                }
                if sum_exp > 0.0 {
                    (1.0 / sum_exp).clamp(0.0, 1.0)
                } else {
                    0.0
                }
            };

            let token = lookup_ctc_token(best_idx, dictionary);
            if !token.is_empty() {
                chars.push(token);
                confidences.push(prob);
                step_positions.push(t);
            }
        }
        prev_idx = best_idx;
    }

    if chars.is_empty() {
        return RecognitionResult {
            text: String::new(),
            confidence: 0.0,
            char_boxes: Vec::new(),
        };
    }

    let mean_conf = confidences.iter().copied().sum::<f32>() / confidences.len() as f32;
    let step_w = line_bbox.width().max(1.0) / time_steps as f64;
    let char_boxes = chars
        .iter()
        .zip(step_positions.iter())
        .map(|(ch, &t)| {
            let cx0 = (line_bbox.x0 + t as f64 * step_w).min(line_bbox.x1);
            let cx1 = (cx0 + step_w.max(2.0)).min(line_bbox.x1);
            CharBox {
                character: ch.clone(),
                x0: cx0,
                y0: line_bbox.y0,
                x1: cx1,
                y1: line_bbox.y1,
            }
        })
        .collect();

    RecognitionResult {
        text: chars.concat(),
        confidence: mean_conf.clamp(0.0, 1.0),
        char_boxes,
    }
}

fn lookup_ctc_token(token_idx: usize, dictionary: &[String]) -> String {
    if token_idx == 0 {
        return String::new();
    }
    let dict_pos = token_idx - 1;
    if let Some(s) = dictionary.get(dict_pos) {
        return s.clone();
    }
    // Space token is commonly placed right after the last dictionary entry in PP-OCR.
    if dict_pos == dictionary.len() {
        return " ".to_string();
    }
    // Fallback printable ASCII mapping when running without an external dictionary file.
    if dictionary.is_empty() && (1..=95).contains(&token_idx) {
        let ascii = (31 + token_idx as u8) as char;
        return ascii.to_string();
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_nms_layout_boxes_suppresses_duplicates() {
        let boxes = vec![
            LayoutBox {
                x0: 10.0,
                y0: 20.0,
                x1: 200.0,
                y1: 80.0,
                class_id: 0,
                class_name: "text".to_string(),
                confidence: 0.92,
            },
            LayoutBox {
                x0: 12.0,
                y0: 22.0,
                x1: 198.0,
                y1: 79.0,
                class_id: 0,
                class_name: "text".to_string(),
                confidence: 0.75,
            },
            LayoutBox {
                x0: 10.0,
                y0: 120.0,
                x1: 200.0,
                y1: 200.0,
                class_id: 5,
                class_name: "table".to_string(),
                confidence: 0.88,
            },
        ];

        let kept = nms_layout_boxes(boxes, 0.45, 0.85);
        assert_eq!(kept.len(), 2);
        assert_eq!(kept[0].confidence, 0.92);
        assert_eq!(kept[1].class_name, "table");
    }

    #[test]
    fn test_detector_six_col_parsing() {
        // Two PP-DocLayout rows: `[class_id, score, x0, y0, x1, y1]`
        let data = vec![
            1.0, 0.91, 50.0, 40.0, 550.0, 90.0,
            1.0, 0.60, 52.0, 41.0, 548.0, 89.0, // overlapping duplicate
            5.0, 0.87, 50.0, 150.0, 550.0, 400.0,
        ];
        let boxes = extract_layout_boxes_from_detector(
            &data,
            &[3, 6],
            600.0,
            800.0,
            600.0,
            800.0,
            0.35,
        );
        assert_eq!(boxes.len(), 2);
        assert_eq!(boxes[0].y0, 40.0);
        assert_eq!(boxes[1].y0, 150.0);
    }

    #[test]
    fn test_dbnet_connected_components() {
        let mut prob = vec![0.05f32; 32 * 64];
        // Draw one horizontal text line bar
        for y in 6..10 {
            for x in 8..48 {
                prob[y * 64 + x] = 0.85;
            }
        }
        let boxes = extract_text_boxes_from_prob_map(&prob, 32, 64, 640.0, 320.0, 0.3, 0.5, 1.5);
        assert_eq!(boxes.len(), 1);
        assert!(boxes[0].x0 < 80.0 && boxes[0].x1 > 480.0);
    }

    #[test]
    fn test_ctc_greedy_decode_collapses_blanks_and_repeats() {
        let dict = vec!["H".to_string(), "i".to_string(), "!".to_string()];
        // Vocab = 4: [blank(0), 'H'(1), 'i'(2), '!'(3)]
        // Steps: H, H, blank, i, !, !
        let probs: Vec<f32> = vec![
            0.05, 0.90, 0.03, 0.02, // H
            0.05, 0.88, 0.04, 0.03, // H (repeat collapsed)
            0.92, 0.03, 0.03, 0.02, // blank
            0.04, 0.03, 0.90, 0.03, // i
            0.03, 0.02, 0.05, 0.90, // !
            0.04, 0.02, 0.04, 0.90, // ! (repeat collapsed)
        ];
        let res = ctc_greedy_decode(&probs, 6, 4, &dict, &BBox::new(10.0, 20.0, 70.0, 40.0));
        assert_eq!(res.text, "Hi!");
        assert!(res.confidence > 0.85);
        assert_eq!(res.char_boxes.len(), 3);
    }
}