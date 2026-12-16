//! CAPTCHAs: an image of a few random characters that a person can read, but a bot
//! filling in forms can't. Each one is stored in the database until it's answered.

use axum::{
    Router,
    extract::{Path, State},
    http::header,
    response::IntoResponse,
    routing::get,
};
use std::{io::Cursor, sync::LazyLock};

use ab_glyph::{FontRef, PxScale};
use chrono::{DateTime, Duration, Utc};
use image::{ImageFormat, Rgb, RgbImage, Rgba, RgbaImage};
use imageproc::{
    drawing::{draw_line_segment_mut, draw_text_mut},
    geometric_transformations::{Border, Interpolation, rotate_about_center},
};
use rand::{RngExt, seq::IndexedRandom};
use sqlx::{FromRow, SqlitePool};
use uuid::Uuid;

use crate::{
    error::{AppError, AppResult},
    state::AppState,
};

const CAPTCHA_LENGTH: usize = 5;
const CAPTCHA_LIFETIME_MINUTES: i64 = 10;
// No 0/o or 1/l/i: they're too easy to confuse in a distorted image
const CAPTCHA_ALPHABET: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";

#[derive(Debug, FromRow)]
pub struct Captcha {
    pub id: Uuid,
    pub text: String,
    pub created: DateTime<Utc>,
}

fn expired_before() -> DateTime<Utc> {
    Utc::now() - Duration::minutes(CAPTCHA_LIFETIME_MINUTES)
}

/// Create and store a new CAPTCHA, removing any that have expired.
pub async fn create_captcha(db: &SqlitePool) -> sqlx::Result<Captcha> {
    sqlx::query("DELETE FROM captcha WHERE created < $1")
        .bind(expired_before())
        .execute(db)
        .await?;

    let text = random_text();

    sqlx::query_as("INSERT INTO captcha (id, text, created) VALUES ($1, $2, $3) RETURNING *")
        .bind(Uuid::new_v4())
        .bind(text)
        .bind(Utc::now())
        .fetch_one(db)
        .await
}

/// Random characters from the alphabet. (In a function of its own because the random
/// number generator can't be held across an `.await`: it belongs to the current thread.)
fn random_text() -> String {
    let mut rng = rand::rng();
    (0..CAPTCHA_LENGTH)
        .map(|_| *CAPTCHA_ALPHABET.choose(&mut rng).unwrap() as char)
        .collect()
}

/// Check an answer. Each CAPTCHA can only be tried once, right or wrong,
/// so it's deleted as it's read.
pub async fn verify_captcha(db: &SqlitePool, id: Uuid, text: &str) -> sqlx::Result<bool> {
    let captcha: Option<Captcha> = sqlx::query_as("DELETE FROM captcha WHERE id = $1 RETURNING *")
        .bind(id)
        .fetch_optional(db)
        .await?;
    Ok(captcha.is_some_and(|captcha| captcha.created > expired_before() && captcha.text == text.trim().to_lowercase()))
}

/// The font for the CAPTCHA text, built into the program. Liberation Sans Bold,
/// under the SIL Open Font License (see assets/fonts).
static FONT: LazyLock<FontRef<'static>> =
    LazyLock::new(|| FontRef::try_from_slice(include_bytes!("../assets/fonts/LiberationSans-Bold.ttf")).unwrap());

const WIDTH: u32 = 280;
const HEIGHT: u32 = 90;

/// Draw the CAPTCHA's text as a PNG image: each character tilted and a little out
/// of line, in a different colour, with lines and dots over the top.
pub fn captcha_png(text: &str) -> Vec<u8> {
    let mut rng = rand::rng();
    let mut image = RgbImage::from_pixel(WIDTH, HEIGHT, Rgb([245, 245, 245]));

    let step = (WIDTH - 40) / text.chars().count().max(1) as u32;
    for (i, c) in text.chars().enumerate() {
        // Draw the character on its own small, transparent tile, then tilt it
        let mut tile = RgbaImage::new(70, 80);
        let colour = Rgba([
            rng.random_range(0..120),
            rng.random_range(0..120),
            rng.random_range(0..120),
            255,
        ]);
        let scale = PxScale::from(rng.random_range(48.0..62.0));
        draw_text_mut(&mut tile, colour, 12, 4, scale, &*FONT, &c.to_string());
        let tile = rotate_about_center(
            &tile,
            rng.random_range(-0.45..0.45),
            Interpolation::Bilinear,
            Border::Constant(Rgba([0, 0, 0, 0])),
        );

        let x = 15 + i as i64 * step as i64 + rng.random_range(-4..4);
        let y = rng.random_range(-2..14);
        overlay_rgba(&mut image, &tile, x, y);
    }

    // Lines and dots across the text make it harder for software to read
    for _ in 0..5 {
        let start = (
            rng.random_range(0.0..WIDTH as f32),
            rng.random_range(0.0..HEIGHT as f32),
        );
        let end = (
            rng.random_range(0.0..WIDTH as f32),
            rng.random_range(0.0..HEIGHT as f32),
        );
        let colour = Rgb([
            rng.random_range(60..160),
            rng.random_range(60..160),
            rng.random_range(60..160),
        ]);
        draw_line_segment_mut(&mut image, start, end, colour);
        draw_line_segment_mut(&mut image, (start.0, start.1 + 1.0), (end.0, end.1 + 1.0), colour);
    }
    for _ in 0..400 {
        let (x, y) = (rng.random_range(0..WIDTH), rng.random_range(0..HEIGHT));
        image.put_pixel(
            x,
            y,
            Rgb([
                rng.random_range(0..200),
                rng.random_range(0..200),
                rng.random_range(0..200),
            ]),
        );
    }

    let mut png = Vec::new();
    image.write_to(&mut Cursor::new(&mut png), ImageFormat::Png).unwrap();
    png
}

/// Draw a tile with transparency onto the image, blending the edges.
fn overlay_rgba(image: &mut RgbImage, tile: &RgbaImage, x: i64, y: i64) {
    for (tx, ty, pixel) in tile.enumerate_pixels() {
        let (px, py) = (x + tx as i64, y + ty as i64);
        if pixel[3] == 0 || px < 0 || py < 0 || px >= WIDTH as i64 || py >= HEIGHT as i64 {
            continue;
        }
        let alpha = pixel[3] as f32 / 255.0;
        let under = image.get_pixel_mut(px as u32, py as u32);
        for channel in 0..3 {
            under[channel] = (pixel[channel] as f32 * alpha + under[channel] as f32 * (1.0 - alpha)) as u8;
        }
    }
}

pub fn router() -> Router<AppState> {
    Router::new().route("/captcha/{file}", get(captcha_image))
}

/// The image for `/captcha/{id}.png`.
async fn captcha_image(State(state): State<AppState>, Path(file): Path<String>) -> AppResult<impl IntoResponse> {
    let not_found = || AppError::NotFound("No such CAPTCHA.".into());
    let id = file
        .strip_suffix(".png")
        .and_then(|id| Uuid::parse_str(id).ok())
        .ok_or_else(not_found)?;
    let captcha: Captcha = sqlx::query_as("SELECT * FROM captcha WHERE id = $1")
        .bind(id)
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(not_found)?;

    let png = captcha_png(&captcha.text);
    Ok((
        [(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "no-store")],
        png,
    ))
}
