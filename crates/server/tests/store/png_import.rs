//! PNG imports into a project with a locked palette.
use pixelator_render::images::{import_png, render_png};

use super::*;

#[test]
fn rejects_unknown_imported_colors_in_a_locked_project_without_leaving_an_asset() {
    let store = Store::open(":memory:").unwrap();
    let initial = store
        .create_project(read(json!({ "name": "Game Boy", "preset": "game-boy" })))
        .unwrap();
    let project = store.update_project(&initial.id, read(json!({ "style": merged(json_of(&initial.style), json!({ "paletteLocked": true })) }))).unwrap();
    let doc = import_png(
        &write_png(1, 1, &[255, 0, 0, 255]),
        project.style.max_colors,
        project.style.palette_locked,
    )
    .unwrap();
    let Err(failure) = store.import_document(
        read(json!({ "projectId": project.id, "name": "Red item", "type": "item" })),
        doc,
        "PNG imported",
    ) else {
        panic!("a red pixel entered the locked Game Boy palette");
    };
    assert_eq!(failure.code, "PALETTE_LIMIT");
    assert_eq!(
        store.list_assets(&project.id, None, None).unwrap(),
        Vec::new()
    );
}

#[test]
fn imports_a_fully_transparent_png_into_a_locked_palette_without_introducing_a_foreign_black_swatch()
 {
    let store = Store::open(":memory:").unwrap();
    let initial = store
        .create_project(read(json!({ "name": "Game Boy", "preset": "game-boy" })))
        .unwrap();
    let project = store.update_project(&initial.id, read(json!({ "style": merged(json_of(&initial.style), json!({ "paletteLocked": true })) }))).unwrap();
    let doc = import_png(
        &write_png(2, 1, &[0, 0, 0, 0, 255, 0, 0, 0]),
        project.style.max_colors,
        true,
    )
    .unwrap();
    let imported = store
        .import_document(
            read(json!({ "projectId": project.id, "name": "Empty", "type": "item" })),
            doc.clone(),
            "PNG imported",
        )
        .unwrap();
    assert_eq!(imported.revision.document.palette, project.style.palette);
    assert!(imported.revision.document.palette_locked);
    assert_eq!(
        read_png(&render_png(&imported.revision.document, 1.0, None).unwrap()).data,
        vec![0; 8]
    );
    assert_eq!(doc.palette, ["#00000000", "#000000"]);
}
