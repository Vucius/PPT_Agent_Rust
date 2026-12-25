pub fn argmax_2d(data: &[f32], num_classes: usize, height: usize, width: usize) -> Vec<Vec<usize>> {
    let mut result = vec![vec![0usize; width]; height];
    for (y, row) in result.iter_mut().enumerate().take(height) {
        for (x, cell) in row.iter_mut().enumerate().take(width) {
            let mut max_val = f32::NEG_INFINITY;
            let mut max_class = 0;
            for c in 0..num_classes {
                let idx = c * height * width + y * width + x;
                if data[idx] > max_val {
                    max_val = data[idx];
                    max_class = c;
                }
            }
            *cell = max_class;
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_argmax_2d() {
        // 2 classes, 2x2 grid
        // Class 0 values: [1.0, 0.0, 0.0, 2.0]
        // Class 1 values: [0.0, 3.0, 1.0, 0.0]
        let data = vec![
            1.0, 0.0, 0.0, 2.0, // C0
            0.0, 3.0, 1.0, 0.0, // C1
        ];
        let argmax = argmax_2d(&data, 2, 2, 2);
        assert_eq!(argmax[0][0], 0); // 1.0 > 0.0 -> C0
        assert_eq!(argmax[0][1], 1); // 3.0 > 0.0 -> C1
        assert_eq!(argmax[1][0], 1); // 1.0 > 0.0 -> C1
        assert_eq!(argmax[1][1], 0); // 2.0 > 0.0 -> C0
    }
}
