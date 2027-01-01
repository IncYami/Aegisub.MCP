use super::{FontFace, FontRequest, Result, error, normalized_name, standardized_font_name};
use std::{collections::BTreeSet, path::PathBuf};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STYLE_ITALIC, DWRITE_FONT_STYLE_OBLIQUE,
    DWRITE_INFORMATIONAL_STRING_FULL_NAME, DWRITE_INFORMATIONAL_STRING_TYPOGRAPHIC_FAMILY_NAMES,
    DWriteCreateFactory, IDWriteFactory, IDWriteFont, IDWriteLocalFontFileLoader,
    IDWriteLocalizedStrings,
};
use windows::core::Interface;

fn localized(strings: &IDWriteLocalizedStrings) -> windows::core::Result<Vec<String>> {
    unsafe {
        (0..strings.GetCount())
            .map(|index| {
                let length = strings.GetStringLength(index)? as usize;
                let mut value = vec![0u16; length + 1];
                strings.GetString(index, &mut value)?;
                Ok(String::from_utf16_lossy(&value[..length]))
            })
            .collect()
    }
}

fn preferred_name(strings: &IDWriteLocalizedStrings) -> windows::core::Result<String> {
    let count = unsafe { strings.GetCount() };
    if count == 0 {
        return Ok(String::new());
    }
    let mut selected = 0;
    for index in 0..count {
        let length = unsafe { strings.GetLocaleNameLength(index)? } as usize;
        let mut locale = vec![0u16; length + 1];
        unsafe { strings.GetLocaleName(index, &mut locale)? };
        let locale = String::from_utf16_lossy(&locale[..length]);
        if locale.eq_ignore_ascii_case("en-us") {
            selected = index;
            break;
        }
    }
    let length = unsafe { strings.GetStringLength(selected)? } as usize;
    let mut value = vec![0u16; length + 1];
    unsafe { strings.GetString(selected, &mut value)? };
    Ok(String::from_utf16_lossy(&value[..length]))
}

fn charset(requests: &[FontRequest], names: &BTreeSet<String>, font: &IDWriteFont) -> String {
    let requested = requests
        .iter()
        .filter(|request| names.contains(&normalized_name(&request.font)))
        .flat_map(|request| request.chars.iter().map(|ch| *ch as u32))
        .collect::<BTreeSet<_>>();
    if requested.is_empty() {
        return "0".to_owned();
    }
    let mut chars = BTreeSet::new();
    for codepoint in requested {
        match unsafe { font.HasCharacter(codepoint) } {
            Ok(has) if has.as_bool() => {
                chars.insert(codepoint);
            }
            Ok(_) => {}
            Err(_) => return String::new(),
        }
    }
    if chars.is_empty() {
        return "0".to_owned();
    }
    let mut ranges = Vec::new();
    let mut iter = chars.into_iter();
    let mut first = iter.next().expect("nonempty character set");
    let mut last = first;
    for codepoint in iter {
        if codepoint == last + 1 {
            last = codepoint;
        } else {
            ranges.push(if first == last {
                format!("{first:X}")
            } else {
                format!("{first:X}-{last:X}")
            });
            first = codepoint;
            last = codepoint;
        }
    }
    ranges.push(if first == last {
        format!("{first:X}")
    } else {
        format!("{first:X}-{last:X}")
    });
    ranges.join(" ")
}

fn local_path(font: &IDWriteFont) -> windows::core::Result<Option<PathBuf>> {
    unsafe {
        let face = font.CreateFontFace()?;
        let mut count = 0;
        face.GetFiles(&mut count, None)?;
        // SAFETY: DirectWrite reports the exact number of file slots to initialize.
        let mut files = vec![None; count as usize];
        face.GetFiles(&mut count, Some(files.as_mut_ptr()))?;
        for file in files.into_iter().flatten() {
            let loader = file.GetLoader()?;
            let Ok(loader) = loader.cast::<IDWriteLocalFontFileLoader>() else {
                continue;
            };
            let mut key = std::ptr::null_mut();
            let mut key_size = 0;
            file.GetReferenceKey(
                std::ptr::addr_of_mut!(key),
                std::ptr::addr_of_mut!(key_size),
            )?;
            let length = loader.GetFilePathLengthFromKey(key, key_size)? as usize;
            // SAFETY: The loader writes a UTF-16 path of the reported length plus its terminator.
            let mut path = vec![0u16; length + 1];
            loader.GetFilePathFromKey(key, key_size, &mut path)?;
            // SAFETY: The reference key remains valid while `file` stays alive in this scope.
            return Ok(Some(PathBuf::from(String::from_utf16_lossy(
                &path[..length],
            ))));
        }
        Ok(None)
    }
}

pub(super) fn installed_fonts(requests: &[FontRequest]) -> Result<Vec<FontFace>> {
    discover(requests, false)
}

pub(super) fn variant_fonts(requests: &[FontRequest]) -> Result<Vec<FontFace>> {
    discover(requests, true)
}

fn discover(requests: &[FontRequest], include_variants: bool) -> Result<Vec<FontFace>> {
    let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }
        .map_err(|e| error(format!("Cannot create DirectWrite factory: {e}")))?;
    let mut collection = None;
    unsafe { factory.GetSystemFontCollection(&mut collection, true) }
        .map_err(|e| error(format!("Cannot enumerate installed fonts: {e}")))?;
    let collection = collection.ok_or_else(|| error("DirectWrite returned no font collection"))?;
    let requested_names = requests
        .iter()
        .map(|request| normalized_name(&request.font))
        .collect::<BTreeSet<_>>();
    let mut faces = Vec::new();
    for family_index in 0..unsafe { collection.GetFontFamilyCount() } {
        let family = unsafe { collection.GetFontFamily(family_index) }
            .map_err(|e| error(format!("Cannot read installed font family: {e}")))?;
        let family_names = unsafe { family.GetFamilyNames() }
            .map_err(|e| error(format!("Cannot read installed font family names: {e}")))?;
        let family_name = preferred_name(&family_names)
            .map_err(|e| error(format!("Cannot read installed font family name: {e}")))?;
        let localized_family_names = localized(&family_names)
            .map_err(|e| error(format!("Cannot read installed family names: {e}")))?;
        for font_index in 0..unsafe { family.GetFontCount() } {
            let font = unsafe { family.GetFont(font_index) }
                .map_err(|e| error(format!("Cannot read installed font face: {e}")))?;
            let mut full_names = None;
            let mut exists = windows::core::BOOL(0);
            unsafe {
                font.GetInformationalStrings(
                    DWRITE_INFORMATIONAL_STRING_FULL_NAME,
                    &mut full_names,
                    &mut exists,
                )
            }
            .map_err(|e| error(format!("Cannot read installed full font names: {e}")))?;
            let mut full_names = full_names
                .as_ref()
                .map(localized)
                .transpose()
                .map_err(|e| error(format!("Cannot read installed full font names: {e}")))?
                .unwrap_or_default();
            // DirectWrite can expose Medium and ExtraBold as separate Win32 families.
            if include_variants {
                let mut strings = None;
                unsafe {
                    font.GetInformationalStrings(
                        DWRITE_INFORMATIONAL_STRING_TYPOGRAPHIC_FAMILY_NAMES,
                        &mut strings,
                        &mut exists,
                    )
                }
                .map_err(|e| error(format!("Cannot read typographic family: {e}")))?;
                if let Some(strings) = strings {
                    full_names.extend(
                        localized(&strings)
                            .map_err(|e| error(format!("Cannot read family aliases: {e}")))?,
                    );
                }
            }
            let names = localized_family_names
                .iter()
                .chain(full_names.iter())
                .map(|name| normalized_name(name))
                .collect::<BTreeSet<_>>();
            if names.is_disjoint(&requested_names) || unsafe { font.GetSimulations() }.0 != 0 {
                continue;
            }
            let Some(path) = local_path(&font)
                .map_err(|e| error(format!("Cannot resolve installed font file: {e}")))?
            else {
                continue;
            };
            let extension = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
            if !["ttf", "otf", "ttc", "otc"]
                .iter()
                .any(|ext| extension.eq_ignore_ascii_case(ext))
            {
                continue;
            }
            let family = if family_name.is_empty() {
                full_names.first().cloned().unwrap_or_default()
            } else {
                family_name.clone()
            };
            let face_names = unsafe { font.GetFaceNames() }
                .map_err(|e| error(format!("Cannot read installed face style: {e}")))?;
            let style = preferred_name(&face_names)
                .map_err(|e| error(format!("Cannot read installed face style: {e}")))?;
            let weight = unsafe { font.GetWeight() }.0;
            let weight = match weight {
                ..=149 => 0,
                150..=249 => 40,
                250..=324 => 50,
                325..=374 => 55,
                375..=449 => 80,
                450..=549 => 100,
                550..=624 => 180,
                625..=674 => 190,
                675..=749 => 200,
                750..=849 => 205,
                _ => 210,
            };
            faces.push(FontFace {
                names: localized_family_names
                    .iter()
                    .chain(full_names.iter())
                    .map(|name| normalized_name(name))
                    .collect(),
                family: family.clone(),
                output_name: standardized_font_name(&family, &style),
                weight,
                italic: matches!(
                    unsafe { font.GetStyle() },
                    DWRITE_FONT_STYLE_ITALIC | DWRITE_FONT_STYLE_OBLIQUE
                ),
                charset: charset(requests, &names, &font),
                path,
            });
        }
    }
    Ok(faces)
}
