//! Artist runs: inspections, reviews and the budget.
use super::*;

#[test]
fn requires_inspection_of_the_actual_current_revision_and_invalidates_review_after_a_manual_edit() {
    let (store, project, detail) = setup();
    let run = store.start_run(read(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw and review" }))).unwrap();
    let painted = store
        .apply(
            &detail.asset.id,
            read(request(
                &detail.revision.id,
                "paint",
                json!({ "runId": run.id }),
            )),
        )
        .unwrap();
    let review = json!({ "revisionId": painted.revision.id, "observations": "Body is readable.", "issues": [] });
    app_error(
        store.record_review(&run.id, read(review.clone())),
        "INSPECTION_REQUIRED",
        400,
    );
    app_error(
        store.inspected(&run.id, &detail.asset.id, &detail.revision.id, None),
        "REVISION_CONFLICT",
        409,
    );
    store
        .inspected(&run.id, &detail.asset.id, &painted.revision.id, None)
        .unwrap();
    store.record_review(&run.id, read(review.clone())).unwrap();
    let changed = store
        .apply(
            &detail.asset.id,
            read(request(
                &painted.revision.id,
                "manual-edit",
                json!({ "actor": "human" }),
            )),
        )
        .unwrap();
    app_error(
        store.record_review(&run.id, read(review.clone())),
        "INSPECTION_REQUIRED",
        400,
    );
    app_error(
        store.finish_run(&run.id, RunStatus::Completed),
        "REVIEW_REQUIRED",
        400,
    );
    store
        .inspected(&run.id, &detail.asset.id, &changed.revision.id, None)
        .unwrap();
    store
        .record_review(
            &run.id,
            read(merged(review, json!({ "revisionId": changed.revision.id }))),
        )
        .unwrap();
    assert_eq!(
        store
            .finish_run(&run.id, RunStatus::Completed)
            .unwrap()
            .status,
        RunStatus::Completed
    );
}

#[test]
fn allows_only_needs_review_when_the_final_visual_review_has_unresolved_issues() {
    let (store, project, detail) = setup();
    let run = store
        .start_run(read(
            json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Draw body" }),
        ))
        .unwrap();
    let painted = store
        .apply(
            &detail.asset.id,
            read(request(
                &detail.revision.id,
                "paint",
                json!({ "runId": run.id }),
            )),
        )
        .unwrap();
    store
        .inspected(&run.id, &detail.asset.id, &painted.revision.id, None)
        .unwrap();
    store
        .record_review(&run.id, read(json!({ "revisionId": painted.revision.id, "observations": "The body is present but equipment is missing.", "issues": ["Missing sword"] })))
        .unwrap();
    app_error(
        store.finish_run(&run.id, RunStatus::Completed),
        "NEEDS_REVIEW",
        400,
    );
    assert_eq!(
        store
            .finish_run(&run.id, RunStatus::NeedsReview)
            .unwrap()
            .status,
        RunStatus::NeedsReview
    );
}

#[test]
fn does_not_complete_a_technically_valid_but_empty_asset() {
    let (store, project, detail) = setup();
    let run = store
        .start_run(read(
            json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Empty draft" }),
        ))
        .unwrap();
    store
        .inspected(&run.id, &detail.asset.id, &detail.revision.id, None)
        .unwrap();
    store.record_review(&run.id, read(json!({ "revisionId": detail.revision.id, "observations": "The canvas is transparent.", "issues": [] }))).unwrap();
    app_error(
        store.finish_run(&run.id, RunStatus::Completed),
        "NEEDS_REVIEW",
        400,
    );
    assert_eq!(
        store
            .finish_run(&run.id, RunStatus::NeedsReview)
            .unwrap()
            .status,
        RunStatus::NeedsReview
    );
}

#[test]
fn sizes_the_review_and_batch_budget_by_the_requested_quality() {
    let (store, project, detail) = setup();
    assert_match(
        &run_limits_json(),
        &json!({ "draft": { "reviews": 2, "batches": 40 }, "standard": { "reviews": 4, "batches": 120, "targetMinutes": 10 }, "polished": { "reviews": 8, "batches": 400, "targetMinutes": null } }),
    );
    let standard = store
        .start_run(read(
            json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Default" }),
        ))
        .unwrap();
    assert_eq!(standard.quality, None);
    assert_json_eq(
        &run_budget(&standard),
        &json!({ "quality": "standard", "reviews": { "used": 0, "max": 4 }, "batches": { "used": 0, "max": 120 }, "targetMinutes": 10 }),
    );
    store
        .finish_run(&standard.id, RunStatus::Cancelled)
        .unwrap();
    let unknown = json!({ "projectId": project.id, "prompt": "Bad", "quality": "perfect" });
    assert!(parse::<RunInput>(&unknown).is_err());

    let draft = store.start_run(read(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Quick sketch", "quality": "draft" }))).unwrap();
    let mut head = store
        .apply(
            &detail.asset.id,
            read(request(
                &detail.revision.id,
                "draft-1",
                json!({ "runId": draft.id }),
            )),
        )
        .unwrap();
    let review = |head: &ApplyResult| {
        store.inspected(&draft.id, &detail.asset.id, &head.revision.id, None)?;
        store.record_review(&draft.id, read(json!({ "revisionId": head.revision.id, "observations": "Looked at it.", "issues": [], "reviewer": "independent" })))
    };
    review(&head).unwrap();
    head = store
        .apply(&detail.asset.id, read(request(&head.revision.id, "draft-2", json!({ "runId": draft.id, "operations": [{ "op": "pixels", "layerId": "body", "points": [[4, 4, 2]] }] }))))
        .unwrap();
    assert_eq!(
        review(&head)
            .unwrap()
            .reviews
            .iter()
            .map(|item| item.reviewer)
            .collect::<Vec<_>>(),
        [Some(Reviewer::Independent), Some(Reviewer::Independent)]
    );
    let failure = review(&head).unwrap_err();
    assert_eq!(
        (failure.code.as_str(), failure.message.as_str()),
        (
            "RUN_LIMIT",
            "At most one first review and 1 correction rounds for a draft run."
        )
    );
    app_error(
        store.apply(
            &detail.asset.id,
            read(request(
                &head.revision.id,
                "draft-3",
                json!({ "runId": draft.id }),
            )),
        ),
        "RUN_LIMIT",
        400,
    );
    assert_match(
        &json_of(&store.finish_run(&draft.id, RunStatus::Completed).unwrap()),
        &json!({ "status": "completed", "quality": "draft" }),
    );

    let polished = store.start_run(read(json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Best result", "quality": "polished" }))).unwrap();
    for round in 0..5 {
        head = store
            .apply(
                &detail.asset.id,
                read(request(&head.revision.id, &format!("polish-{round}"), json!({ "runId": polished.id, "operations": [{ "op": "pixels", "layerId": "body", "points": [[round, 6, 1]] }] }))),
            )
            .unwrap();
        store
            .inspected(&polished.id, &detail.asset.id, &head.revision.id, None)
            .unwrap();
        store.record_review(&polished.id, read(json!({ "revisionId": head.revision.id, "observations": format!("Round {round}."), "issues": [] }))).unwrap();
    }
    assert_match(
        &run_budget(&store.get_run(&polished.id).unwrap()),
        &json!({ "quality": "polished", "reviews": { "used": 5, "max": 8 }, "batches": { "used": 5, "max": 400 } }),
    );
}

#[test]
fn adds_up_the_frames_inspected_for_one_revision_and_starts_over_after_an_edit() {
    let (store, project, _) = setup();
    let run = store
        .start_run(read(
            json!({ "projectId": project.id, "prompt": "Long animation" }),
        ))
        .unwrap();
    let created = store
        .create_asset(read(json!({ "projectId": project.id, "runId": run.id, "name": "Walk", "type": "character", "width": 4, "height": 4, "frames": [{ "id": "a" }, { "id": "b" }, { "id": "c" }] })))
        .unwrap();
    let drawn = store
        .apply(
            &created.asset.id,
            read(json!({ "expectedRevision": created.revision.id, "requestId": "walk", "runId": run.id, "actor": "agent", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "pixels", "layerId": "body", "frameIds": "all", "points": [[1, 1, 1]] }] })),
        )
        .unwrap();
    let inspected = |revision_id: &str, frame_ids: Option<&[&str]>| {
        let frame_ids = frame_ids.map(strings);
        let seen = store
            .inspected(
                &run.id,
                &created.asset.id,
                revision_id,
                frame_ids.as_deref(),
            )
            .unwrap();
        (seen.inspected_frame_ids, seen.missing_frame_ids)
    };
    assert_eq!(
        inspected(&drawn.revision.id, Some(&["c"])),
        (strings(&["c"]), strings(&["a", "b"]))
    );
    assert_eq!(
        inspected(&drawn.revision.id, Some(&["a", "c"])),
        (strings(&["a", "c"]), strings(&["b"]))
    );
    store.record_review(&run.id, read(json!({ "revisionId": drawn.revision.id, "observations": "Two of three frames.", "issues": [] }))).unwrap();
    app_error(
        store.finish_run(&run.id, RunStatus::Completed),
        "REVIEW_REQUIRED",
        400,
    );
    assert_eq!(
        inspected(&drawn.revision.id, Some(&["b"])),
        (strings(&["a", "b", "c"]), Vec::new())
    );
    let edited = store
        .apply(
            &created.asset.id,
            read(json!({ "expectedRevision": drawn.revision.id, "requestId": "walk-2", "runId": run.id, "actor": "agent", "editScope": { "layerIds": ["body"], "frameIds": ["a"] }, "operations": [{ "op": "pixels", "layerId": "body", "points": [[2, 2, 1]] }] })),
        )
        .unwrap();
    assert_eq!(store.get_run(&run.id).unwrap().inspected_frame_ids, None);
    assert_eq!(
        inspected(&edited.revision.id, Some(&["a"])),
        (strings(&["a"]), strings(&["b", "c"]))
    );
    assert_eq!(
        inspected(&edited.revision.id, None),
        (strings(&["a", "b", "c"]), Vec::new())
    );
    store.record_review(&run.id, read(json!({ "revisionId": edited.revision.id, "observations": "All frames.", "issues": [] }))).unwrap();
    assert_eq!(
        store
            .finish_run(&run.id, RunStatus::Completed)
            .unwrap()
            .status,
        RunStatus::Completed
    );
}
