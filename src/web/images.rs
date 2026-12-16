use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageReader, codecs::jpeg::JpegEncoder, imageops::FilterType};
use uuid::Uuid;

use crate::{
    config::Settings,
    error::{AppError, AppResult},
};

const COVER_IMAGE_SIZE: (u32, u32) = (1900, 600);
const PROFILE_IMAGE_SIZE: (u32, u32) = (128, 128); // shown at 64x64, sharp on high-resolution screens
pub const MAX_UPLOAD_BYTES: usize = 10 * 1024 * 1024; // 10 MB

pub async fn save_cover_image(data: Vec<u8>, settings: &Settings) -> AppResult<String> {
    save_image(data, COVER_IMAGE_SIZE, settings).await
}

pub async fn save_profile_image(data: Vec<u8>, settings: &Settings) -> AppResult<String> {
    save_image(data, PROFILE_IMAGE_SIZE, settings).await
}

/// Check, crop and resize an uploaded image, then save it as a JPEG.
/// Returns the URL path to the saved image.
async fn save_image(data: Vec<u8>, size: (u32, u32), settings: &Settings) -> AppResult<String> {
    if data.len() > MAX_UPLOAD_BYTES {
        return Err(AppError::TooLarge("Image is too large.".into()));
    }

    // Decoding and resizing an image is slow, CPU-heavy work: run it on a thread
    // set aside for blocking work, so it doesn't hold up other requests
    let jpeg = tokio::task::spawn_blocking(move || resize_image(&data, size))
        .await
        .map_err(anyhow::Error::from)??;

    // Never trust the uploaded file name: generate our own
    let filename = format!("{}.jpg", Uuid::new_v4());
    tokio::fs::create_dir_all(&settings.image_uploads_file_path)
        .await
        .map_err(anyhow::Error::from)?;
    let path = std::path::Path::new(&settings.image_uploads_file_path).join(&filename);
    tokio::fs::write(path, jpeg).await.map_err(anyhow::Error::from)?;

    Ok(format!("{}{filename}", settings.image_uploads_context_path))
}

fn resize_image(data: &[u8], (width, height): (u32, u32)) -> AppResult<Vec<u8>> {
    let invalid = |_| AppError::BadRequest("Upload is not a valid image.".into());

    let mut decoder = ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .map_err(|e| invalid(e.to_string()))?
        .into_decoder()
        .map_err(|e| invalid(e.to_string()))?;
    let orientation = decoder.orientation().map_err(|e| invalid(e.to_string()))?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(|e| invalid(e.to_string()))?;

    // Respect the camera's orientation, then crop to fill the size without distortion
    image.apply_orientation(orientation);
    let image = image.resize_to_fill(width, height, FilterType::Lanczos3).to_rgb8();

    let mut jpeg = Vec::new();
    image
        .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, 85))
        .map_err(anyhow::Error::from)?;
    Ok(jpeg)
}
