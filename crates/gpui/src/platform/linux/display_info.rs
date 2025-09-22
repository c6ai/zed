use anyhow::{Context, Result};
use std::process::Command;

/// Display information for font rendering on Linux
#[derive(Debug, Clone)]
pub struct DisplayInfo {
    /// Display gamma value, typically 1.0-3.0, with 2.2 being sRGB standard
    pub gamma: f32,
    /// Grayscale enhanced contrast value for ClearType-style rendering
    pub grayscale_enhanced_contrast: f32,
}

impl DisplayInfo {
    /// Get display information, attempting to detect actual values from the system
    pub fn detect() -> Self {
        let gamma = detect_display_gamma();
        let grayscale_enhanced_contrast = detect_grayscale_enhanced_contrast();

        Self {
            gamma,
            grayscale_enhanced_contrast,
        }
    }
}

/// Detect display gamma from system configuration
fn detect_display_gamma() -> f32 {
    // Check for explicit override first
    if let Ok(gamma_str) = std::env::var("ZED_DISPLAY_GAMMA") {
        if let Ok(gamma) = gamma_str.parse::<f32>() {
            if (1.0..=3.0).contains(&gamma) {
                log::debug!("Using display gamma from ZED_DISPLAY_GAMMA: {}", gamma);
                return gamma;
            } else {
                log::warn!("Invalid ZED_DISPLAY_GAMMA value: {}, using default", gamma);
            }
        }
    }

    // Try to get gamma from X11 display
    if let Ok(gamma) = get_x11_gamma() {
        log::debug!("Detected X11 display gamma: {}", gamma);
        return gamma;
    }

    // Try to get gamma from Wayland/system settings
    if let Ok(gamma) = get_wayland_gamma() {
        log::debug!("Detected system display gamma: {}", gamma);
        return gamma;
    }

    // Fall back to sRGB standard gamma
    let default_gamma = 2.2;
    log::debug!("Using default sRGB gamma: {}", default_gamma);
    default_gamma
}

/// Detect grayscale enhanced contrast for subpixel rendering
fn detect_grayscale_enhanced_contrast() -> f32 {
    // Check for explicit override
    if let Ok(contrast_str) = std::env::var("ZED_GRAYSCALE_ENHANCED_CONTRAST") {
        if let Ok(contrast) = contrast_str.parse::<f32>() {
            if (0.0..=2.0).contains(&contrast) {
                log::debug!(
                    "Using grayscale enhanced contrast from environment: {}",
                    contrast
                );
                return contrast;
            }
        }
    }

    // Try to detect from fontconfig settings
    if let Ok(contrast) = get_fontconfig_contrast() {
        log::debug!("Detected fontconfig enhanced contrast: {}", contrast);
        return contrast;
    }

    // Default enhanced contrast value (similar to Windows default)
    let default_contrast = 0.5;
    log::debug!(
        "Using default grayscale enhanced contrast: {}",
        default_contrast
    );
    default_contrast
}

/// Get gamma from X11 display via xrandr
fn get_x11_gamma() -> Result<f32> {
    // Only try X11 detection if we're likely running under X11
    if std::env::var("WAYLAND_DISPLAY").is_ok() {
        return Err(anyhow::anyhow!(
            "Running under Wayland, skipping X11 gamma detection"
        ));
    }

    let output = Command::new("xrandr")
        .arg("--verbose")
        .output()
        .context("Failed to run xrandr command")?;

    if !output.status.success() {
        return Err(anyhow::anyhow!("xrandr command failed"));
    }

    let output_str =
        String::from_utf8(output.stdout).context("Failed to parse xrandr output as UTF-8")?;

    // Look for gamma values in xrandr output
    // Format is typically: "Gamma: 1.0:1.0:1.0" or "gamma: 1.0"
    for line in output_str.lines() {
        if let Some(gamma) = parse_gamma_line(line) {
            return Ok(gamma);
        }
    }

    Err(anyhow::anyhow!(
        "No gamma information found in xrandr output"
    ))
}

/// Parse gamma value from xrandr output line
fn parse_gamma_line(line: &str) -> Option<f32> {
    let line = line.trim().to_lowercase();

    if line.starts_with("gamma:") {
        // Handle formats like "gamma: 1.0:1.0:1.0" or "gamma: 2.2"
        if let Some(gamma_part) = line.strip_prefix("gamma:").map(|s| s.trim()) {
            // Take the first gamma value (usually they're all the same for RGB)
            if let Some(first_value) = gamma_part.split(':').next() {
                if let Ok(gamma) = first_value.trim().parse::<f32>() {
                    if (0.1..=5.0).contains(&gamma) {
                        return Some(gamma);
                    }
                }
            }
        }
    }

    None
}

/// Get gamma from Wayland/general system settings
fn get_wayland_gamma() -> Result<f32> {
    // Try to read from common Linux display configuration files

    // Check for GNOME settings (via gsettings if available)
    if let Ok(gamma) = get_gnome_gamma() {
        return Ok(gamma);
    }

    // Check for KDE settings
    if let Ok(gamma) = get_kde_gamma() {
        return Ok(gamma);
    }

    Err(anyhow::anyhow!("No Wayland/system gamma settings found"))
}

/// Try to get gamma from GNOME settings
fn get_gnome_gamma() -> Result<f32> {
    // GNOME doesn't typically expose gamma directly through gsettings,
    // but we can check for night light settings which affect color temperature
    if std::env::var("GNOME_DESKTOP_SESSION_ID").is_ok()
        || std::env::var("XDG_CURRENT_DESKTOP")
            .map(|d| d.contains("GNOME"))
            .unwrap_or(false)
    {
        // For now, return sRGB standard for GNOME
        return Ok(2.2);
    }

    Err(anyhow::anyhow!("Not running under GNOME"))
}

/// Try to get gamma from KDE settings
fn get_kde_gamma() -> Result<f32> {
    if std::env::var("KDE_FULL_SESSION").is_ok()
        || std::env::var("XDG_CURRENT_DESKTOP")
            .map(|d| d.contains("KDE"))
            .unwrap_or(false)
    {
        // KDE typically uses sRGB standard gamma
        return Ok(2.2);
    }

    Err(anyhow::anyhow!("Not running under KDE"))
}

/// Try to get enhanced contrast from fontconfig
fn get_fontconfig_contrast() -> Result<f32> {
    // Use fc-match to query font rendering settings
    let output = Command::new("fc-match")
        .arg("--format=%{rgba}")
        .arg("monospace")
        .output()
        .context("Failed to run fc-match")?;

    if output.status.success() {
        let rgba_setting = String::from_utf8_lossy(&output.stdout);
        // Map different subpixel settings to contrast values
        match rgba_setting.trim() {
            "rgb" | "bgr" => Ok(0.5),   // Standard subpixel rendering
            "vrgb" | "vbgr" => Ok(0.4), // Vertical subpixel
            "none" => Ok(0.0),          // No subpixel rendering
            _ => Ok(0.5),               // Default
        }
    } else {
        Err(anyhow::anyhow!("fc-match failed"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_gamma_line() {
        assert_eq!(parse_gamma_line("	Gamma: 1.0:1.0:1.0"), Some(1.0));
        assert_eq!(parse_gamma_line("gamma: 2.2"), Some(2.2));
        assert_eq!(parse_gamma_line("Gamma: 1.8:1.8:1.8"), Some(1.8));
        assert_eq!(parse_gamma_line("Brightness: 1.0"), None);
        assert_eq!(parse_gamma_line("gamma: invalid"), None);
        assert_eq!(parse_gamma_line("gamma: 10.0"), None); // Out of reasonable range
    }

    #[test]
    fn test_display_info_detect() {
        let info = DisplayInfo::detect();
        assert!(info.gamma >= 1.0 && info.gamma <= 3.0);
        assert!(info.grayscale_enhanced_contrast >= 0.0 && info.grayscale_enhanced_contrast <= 2.0);
    }

    #[test]
    fn test_environment_variable_override() {
        std::env::set_var("ZED_DISPLAY_GAMMA", "1.5");
        let gamma = detect_display_gamma();
        assert_eq!(gamma, 1.5);
        std::env::remove_var("ZED_DISPLAY_GAMMA");
    }
}
