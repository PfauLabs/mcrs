use mcrs_minecraft_numeric::lerp;

const GRAY: [f32; 3] = [0.3, 0.59, 0.11];

#[must_use]
pub fn float_alpha_blend(subject: f32, value: f32, alpha: f32) -> f32 {
    lerp(alpha, subject, value)
}

#[must_use]
pub fn rgb_alpha_blend(subject: [f32; 3], [red, green, blue, alpha]: [f32; 4]) -> [f32; 3] {
    if alpha == 0.0 {
        return subject;
    }
    let mut out = subject;
    for (slot, target) in out.iter_mut().zip([red, green, blue]) {
        *slot = lerp(alpha, *slot, target);
    }
    out
}

#[must_use]
pub fn argb_alpha_blend(subject: [f32; 4], argument: [f32; 4]) -> [f32; 4] {
    let [red, green, blue, alpha] = argument;
    if alpha == 1.0 {
        return argument;
    }
    if alpha == 0.0 {
        return subject;
    }
    let [subject_red, subject_green, subject_blue, subject_alpha] = subject;
    let combined = alpha + subject_alpha * (1.0 - alpha);
    let blend = |a: f32, s: f32| (a * alpha + s * (combined - alpha)) / combined;
    [
        blend(red, subject_red),
        blend(green, subject_green),
        blend(blue, subject_blue),
        combined,
    ]
}

#[must_use]
pub fn argb_multiply(subject: [f32; 4], argument: [f32; 4]) -> [f32; 4] {
    let mut out = subject;
    for (slot, factor) in out.iter_mut().zip(argument) {
        *slot *= factor;
    }
    out
}

#[must_use]
pub fn rgb_blend_to_gray(subject: [f32; 3], brightness: f32, factor: f32) -> [f32; 3] {
    let target = gray(subject, brightness);
    subject.map(|channel| lerp(factor, channel, target))
}

#[must_use]
pub fn argb_blend_to_gray(subject: [f32; 4], brightness: f32, factor: f32) -> [f32; 4] {
    let [red, green, blue, alpha] = subject;
    let [red, green, blue] = rgb_blend_to_gray([red, green, blue], brightness, factor);
    [red, green, blue, alpha]
}

fn gray([red, green, blue]: [f32; 3], brightness: f32) -> f32 {
    let [red_weight, green_weight, blue_weight] = GRAY;
    let gray = red_weight * red + green_weight * green + blue_weight * blue;
    (gray * brightness).clamp(0.0, 1.0)
}
