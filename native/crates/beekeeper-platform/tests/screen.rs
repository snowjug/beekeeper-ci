//! Pictures of the screen as files: never written over, opened only from their own folder, with the right colours.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use beekeeper_core::actions::{ErrorKind, Platform};
use beekeeper_core::scroll::engine::Area;
use beekeeper_platform::screen::{black_out, from_bgrx, inside, overwrite, png_size, rgba, save};
use beekeeper_platform::{SystemPlatform, guarded};

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("bk-screen-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_picture_is_a_new_file_and_is_opened_only_from_its_folder() {
    let root = folder("save");
    let pictures = root.join("Beekeeper");
    let first = save(&pictures, "Screenshot", b"one").unwrap();
    let second = save(&pictures, "Screenshot", b"two").unwrap();
    assert_eq!(first, pictures.join("Screenshot.png"));
    assert_eq!(second, pictures.join("Screenshot (2).png"));
    assert_eq!(fs::read(&first).unwrap(), b"one");
    assert!(inside(&pictures, &first));
    let outside = root.join("secret.png");
    fs::write(&outside, b"x").unwrap();
    assert!(!inside(&pictures, &outside));
    assert!(!inside(&pictures, &pictures.join("..").join("secret.png")));
    assert!(!inside(&pictures, &pictures));
    // What is not written under the folder is refused unresolved, so that a UNC path is never opened.
    #[cfg(unix)]
    {
        let link = root.join("link.png");
        std::os::unix::fs::symlink(&first, &link).unwrap();
        assert!(!inside(&pictures, &link));
    }
    // Writing over a picture is for the pictures of the folder alone.
    overwrite(&pictures, &first, b"three").unwrap();
    assert_eq!(fs::read(&first).unwrap(), b"three");
    assert!(overwrite(&pictures, &outside, b"y").is_err());
    assert_eq!(fs::read(&outside).unwrap(), b"x");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn capture_studio_saves_into_the_set_folder_and_else_into_pictures() {
    let root = folder("capture");
    let pictures = root.join("Beekeeper");
    let shots = root.join("Shots");
    let platform = SystemPlatform::new(root.join("data"), Some(pictures.clone()));
    platform.set_capture_folder(Some(shots.clone()));
    let path = platform.save_capture("Beekeeper", b"one").unwrap();
    assert_eq!(path, shots.join("Beekeeper.png").to_string_lossy());
    platform.overwrite_picture(&path, b"two").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"two");
    // A folder that can't be made: Pictures/Beekeeper takes the picture, and the other is no longer written to.
    fs::write(root.join("file"), b"x").unwrap();
    platform.set_capture_folder(Some(root.join("file").join("no")));
    let kept = platform.save_capture("Beekeeper", b"three").unwrap();
    assert_eq!(kept, pictures.join("Beekeeper.png").to_string_lossy());
    assert!(platform.overwrite_picture(&path, b"four").is_err());
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn a_save_stopped_or_held_back_on_the_way_writes_nothing() {
    let root = folder("revoked");
    let pictures = root.join("Beekeeper");
    let platform = SystemPlatform::new(root.join("data"), Some(pictures.clone()));
    // Revoked from the `asked`th time the gate is asked: after the set folder failed (as one on a share that hangs),
    // then, with that folder gone, once the file is made.
    let from = |asked: u32| {
        let times = AtomicU32::new(0);
        move || times.fetch_add(1, Ordering::SeqCst) >= asked
    };
    fs::write(root.join("file"), b"x").unwrap();
    for (folder, asked) in [(Some(root.join("file").join("no")), 1), (None, 2)] {
        platform.set_capture_folder(folder);
        let stopped = guarded(
            from(asked),
            || false,
            || platform.save_capture("Beekeeper", b"one"),
        );
        let locked = guarded(
            || false,
            from(asked),
            || platform.save_capture("Beekeeper", b"one"),
        );
        assert!(stopped.is_err());
        assert_eq!(locked.unwrap_err().kind, ErrorKind::ReadOnly);
        assert!(!pictures.join("Beekeeper.png").exists());
    }
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn nothing_goes_to_the_bin_once_read_only_mode_is_on_or_the_request_was_stopped() {
    let root = folder("bin");
    let platform = SystemPlatform::new(root.join("data"), Some(root.join("Beekeeper")));
    let path = platform.save_capture("Beekeeper", b"one").unwrap();
    let locked = guarded(|| false, || true, || platform.trash_picture(&path));
    assert_eq!(locked.unwrap_err().kind, ErrorKind::ReadOnly);
    assert!(guarded(|| true, || false, || platform.trash_picture(&path)).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"one");
    let _ = fs::remove_dir_all(&root);
}

#[test]
fn sensitive_programs_are_painted_black_in_a_picture() {
    // One red and one blue pixel; the box covers the blue one and more than the picture has.
    let picture = from_bgrx(2, 1, &[0, 0, 255, 0, 255, 0, 0, 0]).unwrap();
    let over = Area {
        x: 1,
        y: -2,
        width: 5,
        height: 5,
    };
    let painted = black_out(&picture.png, &[over]).unwrap();
    let (_, _, pixels) = rgba(&painted).unwrap();
    assert_eq!(pixels, [255, 0, 0, 255, 0, 0, 0, 255]);
    assert!(black_out(b"GIF89a", &[over]).is_none());
}

#[test]
fn a_screen_encoded_on_several_threads_reads_back_as_it_was() {
    for (width, height) in [(1u32, 1u32), (3, 1), (5, 127), (7, 1031)] {
        // Every value a byte can have, so that the sums wrap, and rows that differ from the one above.
        let pixels: Vec<u8> = (0..width * height * 4)
            .map(|at| (at.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        let picture = from_bgrx(width, height, &pixels).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(&picture.png))
            .read_info()
            .unwrap();
        let mut rgb = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut rgb).unwrap();
        reader.finish().unwrap();
        let expected: Vec<u8> = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|pixel| [pixel[2], pixel[1], pixel[0]])
            .collect();
        assert_eq!(rgb, expected, "{width}x{height}");
    }
}

#[test]
fn a_picture_has_the_colours_of_the_screen() {
    // One red and one blue pixel, blue first as the screen gives them.
    let picture = from_bgrx(2, 1, &[0, 0, 255, 0, 255, 0, 0, 0]).unwrap();
    assert_eq!(png_size(&picture.png), Some((2, 1)));
    let decoder = png::Decoder::new(std::io::Cursor::new(&picture.png));
    let mut reader = decoder.read_info().unwrap();
    let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
    reader.next_frame(&mut pixels).unwrap();
    assert_eq!(pixels, [255, 0, 0, 0, 0, 255]);
    // The clipboard takes four bytes a pixel.
    let (width, height, pixels) = rgba(&picture.png).unwrap();
    assert_eq!((width, height), (2, 1));
    assert_eq!(pixels, [255, 0, 0, 255, 0, 0, 255, 255]);
    assert!(from_bgrx(2, 1, &[0; 4]).is_err());
}
