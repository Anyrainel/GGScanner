use std::collections::HashMap;
use std::sync::Arc;

use image::RgbImage;
use yas::{log_debug, log_info, log_warn};

use crate::scanner::common::constants::*;
use crate::scanner::common::coord_scaler::CoordScaler;
use crate::scanner::common::debug_dump::DumpCtx;
use crate::scanner::common::game_controller::GenshinGameController;
use crate::scanner::common::mappings::MappingManager;
use crate::scanner::common::models::GoodArtifact;
use crate::scanner::common::ocr_pool::SharedOcrPools;
use yas::ocr::ImageToText;

use super::models::*;
use super::ui_actions;
use super::ui_actions::{d_action, d_cell, d_transition};

/// A single equip/unequip target with a result ID for tracking.
pub struct EquipTarget {
    pub result_id: String,
    pub artifact: GoodArtifact,
    pub target_location: String,
}

/// Executes equip/unequip operations by navigating character screens.
pub struct EquipManager {
    mappings: Arc<MappingManager>,
    pools: Arc<SharedOcrPools>,
    dump_images: bool,
}

impl EquipManager {
    pub fn new(
        mappings: Arc<MappingManager>,
        pools: Arc<SharedOcrPools>,
        dump_images: bool,
    ) -> Self {
        Self {
            mappings,
            pools,
            dump_images,
        }
    }

    /// Execute a list of equip/unequip targets.
    ///
    /// Strategy: scan through characters in roster order (pressing "next" button).
    /// For each character that has equip targets, open the artifact selection and
    /// process all 5 slots smartly using set-based filtering.
    pub fn execute(
        &self,
        ctrl: &mut GenshinGameController,
        targets: &[EquipTarget],
        progress_fn: Option<&crate::scanner::common::progress::ProgressFn<'_>>,
    ) -> Vec<InstructionResult> {
        // Reads character names, where only the character engine handles 魈.
        let ocr = self.pools.character().v4().get();
        let secondary_ocr = self.pools.character().v5().get();

        let scaler = ctrl.scaler.clone();
        let mut results: HashMap<String, InstructionResult> = HashMap::new();
        let total = targets.len();
        let report = |completed: usize, id: &str| {
            if let Some(pf) = progress_fn {
                pf(completed, total, id, "装备变更 / Equip changes");
            }
        };
        report(0, "");

        // Separate unequip and equip targets — always attempt equip (don't trust location field)
        let unequip_targets: Vec<&EquipTarget> = targets
            .iter()
            .filter(|t| t.target_location.is_empty())
            .collect();

        let equip_targets: Vec<&EquipTarget> = targets
            .iter()
            .filter(|t| !t.target_location.is_empty())
            .collect();

        // Group equip targets by character
        let mut char_groups: HashMap<&str, Vec<&EquipTarget>> = HashMap::new();
        for target in &equip_targets {
            char_groups
                .entry(target.target_location.as_str())
                .or_default()
                .push(target);
        }

        // Process unequip targets first (each needs the artifact's current owner)
        for target in &unequip_targets {
            if ctrl.check_rmb() {
                results.insert(
                    target.result_id.clone(),
                    InstructionResult::failure(
                        target.result_id.clone(),
                        InstructionStatus::Aborted,
                        "用户已停止此装备操作。",
                        "This equip operation was stopped by the user.",
                        None,
                    ),
                );
                report(results.len(), &target.result_id);
                continue;
            }
            let result = self.do_unequip(
                ctrl,
                target,
                &target.artifact.location,
                &ocr,
                &secondary_ocr,
            );
            results.insert(target.result_id.clone(), result);
            report(results.len(), &target.result_id);
        }

        // Process equip targets by scanning character roster in order
        if !char_groups.is_empty() {
            self.process_equip_by_roster_scan(
                ctrl,
                &char_groups,
                &ocr,
                &secondary_ocr,
                &scaler,
                &mut results,
                progress_fn,
                total,
            );
        }

        // Leave character screen after all operations
        let _ = ui_actions::leave_character_screen(ctrl);

        // Return results in target order
        targets
            .iter()
            .map(|t| {
                results.remove(&t.result_id).unwrap_or_else(|| {
                    InstructionResult::failure(
                        t.result_id.clone(),
                        InstructionStatus::Skipped,
                        "未执行此装备操作，因为之前的步骤未能完成。",
                        "This equip operation was not performed because an earlier step did not finish.",
                        None,
                    )
                })
            })
            .collect()
    }

    /// Scan through the character roster in order, processing equip targets
    /// for each character as encountered.
    fn process_equip_by_roster_scan(
        &self,
        ctrl: &mut GenshinGameController,
        char_groups: &HashMap<&str, Vec<&EquipTarget>>,
        ocr: &dyn yas::ocr::ImageToText<image::RgbImage>,
        secondary_ocr: &dyn ImageToText<RgbImage>,
        scaler: &CoordScaler,
        results: &mut HashMap<String, InstructionResult>,
        progress_fn: Option<&crate::scanner::common::progress::ProgressFn<'_>>,
        total: usize,
    ) {
        let report = |completed: usize, id: &str| {
            if let Some(pf) = progress_fn {
                pf(completed, total, id, "装备变更 / Equip changes");
            }
        };
        let mut remaining_chars = char_groups.len();
        let traversal = ui_actions::walk_character_roster(
            ctrl,
            &self.mappings,
            ocr,
            secondary_ocr,
            |ctrl, i, key| {
                if self.dump_images {
                    if let Ok(image) = ctrl.capture_game() {
                        let ctx = DumpCtx::new("debug_images", "manager_equip", i, "");
                        ctx.dump_full(&image);
                        ctx.dump_region("char_name", &image, CHAR_NAME_RECT, scaler);
                    }
                }

                if let Some(targets) = char_groups.get(key) {
                    log_debug!(
                        "[equip_roster] 在位置{}找到{}",
                        "[equip_roster] at position {}, found {}",
                        i,
                        key
                    );
                    let slot_targets: Vec<&EquipTarget> = targets
                        .iter()
                        .filter(|t| !results.contains_key(&t.result_id))
                        .copied()
                        .collect();
                    if !slot_targets.is_empty() {
                        self.equip_character_slots(ctrl, &slot_targets, ocr, scaler, results);
                        remaining_chars -= 1;
                        report(results.len(), key);
                    }
                }
                remaining_chars == 0
            },
        );

        let (status, zh, en, source) = match &traversal {
            Ok(true) => {
                report(results.len(), "");
                return;
            }
            Ok(false) => (
                InstructionStatus::NotFound,
                "未能在角色列表中找到目标角色。请确认目标角色名称和当前账号。",
                "The target character was not found in the character list. Check the target character name and the current account.",
                None,
            ),
            Err(_) if ctrl.cancel_token().reason() == Some(yas::cancel::StopReason::UserAbort) => (
                InstructionStatus::Aborted,
                "用户已停止此装备操作。",
                "This equip operation was stopped by the user.",
                None,
            ),
            Err(e) => (
                InstructionStatus::UiError,
                "无法完成角色列表导航，因此未能装备圣遗物。",
                "Character roster navigation failed, so the artifact was not equipped.",
                Some(e),
            ),
        };

        for targets in char_groups.values() {
            for target in targets {
                results.entry(target.result_id.clone()).or_insert_with(|| {
                    InstructionResult::failure(
                        target.result_id.clone(),
                        status.clone(),
                        zh,
                        en,
                        source,
                    )
                });
            }
        }
        report(results.len(), "");
    }

    /// Process all equip targets for one character, using smart set-based slot ordering.
    ///
    /// Strategy:
    /// 1. Determine the set composition (4pc, 2+2pc, etc.)
    /// 2. Order: flex slot first (own set filter), then main slots (shared filter)
    /// 3. The selection view stays open after equip — just switch slot tabs
    fn equip_character_slots(
        &self,
        ctrl: &mut GenshinGameController,
        targets: &[&EquipTarget],
        ocr: &dyn yas::ocr::ImageToText<image::RgbImage>,
        _scaler: &CoordScaler,
        results: &mut HashMap<String, InstructionResult>,
    ) {
        // Click 圣遗物 menu to show artifact circles
        ctrl.focus_game_window();
        yas::utils::sleep(d_cell() * 2);
        ctrl.click_at(160.0, 293.0); // CHAR_ARTIFACT_MENU
        yas::utils::sleep(d_transition() * 4 / 5);

        // Click "替换" to open selection view
        ctrl.click_at(1720.0, 1010.0); // CHAR_REPLACE_BUTTON
        yas::utils::sleep(d_transition() * 4 / 3);

        // Analyze set composition: flex slots (single-count sets) first, main slots last.
        // The main set filter is applied last so the game remembers it.
        let (flex_indices, main_sets) = analyze_set_composition(targets);

        log_debug!(
            "[equip_slots] flex={:?}, main_sets={:?}, {} 个目标",
            "[equip_slots] flex={:?}, main_sets={:?}, analyzing {} targets",
            flex_indices,
            main_sets,
            targets.len()
        );

        // Build ordered slot list: all flex first, then all non-flex
        let mut ordered: Vec<(usize, &EquipTarget, bool)> = Vec::new(); // (idx, target, is_flex)
        for &fi in &flex_indices {
            ordered.push((fi, targets[fi], true));
        }
        for (i, t) in targets.iter().enumerate() {
            if !flex_indices.contains(&i) {
                ordered.push((i, t, false));
            }
        }

        // Track which set filter is currently active so we don't re-apply unnecessarily.
        let mut active_filter: Option<Vec<String>> = None;

        for &(_idx, target, is_flex) in &ordered {
            if ctrl.check_rmb() {
                results.insert(
                    target.result_id.clone(),
                    InstructionResult::failure(
                        target.result_id.clone(),
                        InstructionStatus::Aborted,
                        "用户已停止此装备操作。",
                        "This equip operation was stopped by the user.",
                        None,
                    ),
                );
                continue;
            }
            if results.contains_key(&target.result_id) {
                continue;
            }

            // Flex slots: each gets its own single-set filter.
            // Main slots: share the main multi-set filter (applied once, stays active).
            let needed_filter: Vec<String> = if is_flex {
                vec![target.artifact.set_key.clone()]
            } else {
                main_sets.clone()
            };

            // Apply set filter if it differs from what's active
            if active_filter.as_ref() != Some(&needed_filter) {
                if needed_filter.len() == 1 {
                    let ok =
                        ui_actions::apply_set_filter(ctrl, &needed_filter[0], &self.mappings, ocr)
                            .unwrap_or(false);
                    if ok {
                        active_filter = Some(needed_filter.clone());
                    }
                } else {
                    let set_refs: Vec<&str> = needed_filter.iter().map(|s| s.as_str()).collect();
                    let count =
                        ui_actions::apply_multi_set_filter(ctrl, &set_refs, &self.mappings, ocr)
                            .unwrap_or(0);
                    if count > 0 {
                        active_filter = Some(needed_filter.clone());
                    }
                }
            }

            // Click slot tab
            if let Err(e) = ui_actions::click_slot_tab(ctrl, &target.artifact.slot_key) {
                log_warn!(
                    "[equip_slot] 点击栏位标签失败: {}",
                    "[equip_slot] click slot tab failed: {}",
                    e
                );
                results.insert(
                    target.result_id.clone(),
                    InstructionResult::failure(
                        target.result_id.clone(),
                        InstructionStatus::UiError,
                        "无法打开目标圣遗物栏位，因此未能完成装备操作。",
                        "The target artifact slot could not be opened, so the equip operation did not finish.",
                        Some(&e),
                    ),
                );
                continue;
            }

            // Check if the currently equipped artifact already matches (live OCR check)
            match ui_actions::check_current_artifact_matches(
                ctrl,
                &target.artifact,
                ocr,
                &self.mappings,
            ) {
                Ok(true) => {
                    let owner_key =
                        match ui_actions::read_selected_artifact_owner(ctrl, ocr, &self.mappings) {
                            Ok((_raw_text, owner_key)) => owner_key,
                            Err(e) => {
                                log_debug!(
                                    "[equip_slot] 读取当前圣遗物归属失败: {}",
                                    "[equip_slot] read selected artifact owner failed: {}",
                                    e
                                );
                                String::new()
                            },
                        };

                    if owner_key == target.target_location {
                        log_info!(
                            "[equip_slot] {} 已正确装备",
                            "[equip_slot] {} already correct",
                            target.result_id
                        );
                        results.insert(
                            target.result_id.clone(),
                            InstructionResult::outcome(
                                target.result_id.clone(),
                                InstructionStatus::AlreadyCorrect,
                            ),
                        );
                        continue;
                    }

                    log_info!(
                        "[equip_slot] {} 匹配当前选中圣遗物，但归属='{}'，直接装备",
                        "[equip_slot] {} matches selected artifact but owner='{}'; equipping it",
                        target.result_id,
                        owner_key
                    );
                    match ui_actions::equip_selected_artifact(ctrl, ocr, "check_current") {
                        Ok(true) => {
                            results.insert(
                                target.result_id.clone(),
                                InstructionResult::outcome(
                                    target.result_id.clone(),
                                    InstructionStatus::Success,
                                ),
                            );
                        },
                        Ok(false) => {
                            results.insert(
                                target.result_id.clone(),
                                InstructionResult::outcome(
                                    target.result_id.clone(),
                                    InstructionStatus::AlreadyCorrect,
                                ),
                            );
                        },
                        Err(e) => {
                            log_warn!(
                                "[equip_slot] 装备当前选中圣遗物失败: {}",
                                "[equip_slot] equip selected artifact failed: {}",
                                e
                            );
                            results.insert(
                                target.result_id.clone(),
                                InstructionResult::failure(
                                    target.result_id.clone(),
                                    InstructionStatus::UiError,
                                    "找到了目标圣遗物，但游戏中的装备操作失败。",
                                    "The target artifact was found, but the in-game equip action failed.",
                                    Some(&e),
                                ),
                            );
                        },
                    }
                    continue;
                },
                Ok(false) => { /* need to find the artifact */ },
                Err(e) => {
                    log_debug!(
                        "[equip_slot] 检查当前圣遗物失败: {}",
                        "[equip_slot] check current failed: {}",
                        e
                    );
                },
            }

            // Search the grid for the target artifact
            match ui_actions::find_artifact_in_grid_with_dump(
                ctrl,
                &target.artifact,
                ocr,
                &self.mappings,
                true,
                self.dump_images,
            ) {
                Ok(true) => {
                    log_info!(
                        "[equip_slot] 装备成功: {}",
                        "[equip_slot] equip success: {}",
                        target.result_id
                    );
                    results.insert(
                        target.result_id.clone(),
                        InstructionResult::outcome(
                            target.result_id.clone(),
                            InstructionStatus::Success,
                        ),
                    );
                },
                Ok(false) => {
                    log_warn!(
                        "[equip_slot] 未找到: {}",
                        "[equip_slot] not found: {}",
                        target.result_id
                    );
                    results.insert(
                        target.result_id.clone(),
                        InstructionResult::failure(
                            target.result_id.clone(),
                            InstructionStatus::NotFound,
                            "未能在圣遗物列表中找到匹配的圣遗物。请确认背包内容和目标数据仍然一致。",
                            "A matching artifact was not found in the artifact list. Check that the inventory and target data are still in sync.",
                            None,
                        ),
                    );
                },
                Err(e) => {
                    log_warn!(
                        "[equip_slot] 装备失败: {}",
                        "[equip_slot] equip error: {}",
                        e
                    );
                    results.insert(
                        target.result_id.clone(),
                        InstructionResult::failure(
                            target.result_id.clone(),
                            InstructionStatus::UiError,
                            "搜索或装备目标圣遗物时发生问题，因此操作未完成。",
                            "A problem occurred while finding or equipping the target artifact, so the operation did not finish.",
                            Some(&e),
                        ),
                    );
                },
            }
        }

        // Return to character detail screen
        ctrl.key_press(enigo::Key::Escape);
        yas::utils::sleep(d_action());
    }

    fn do_unequip(
        &self,
        ctrl: &mut GenshinGameController,
        target: &EquipTarget,
        current_owner: &str,
        ocr: &dyn ImageToText<RgbImage>,
        secondary_ocr: &dyn ImageToText<RgbImage>,
    ) -> InstructionResult {
        match ui_actions::open_character_screen(
            ctrl,
            current_owner,
            &self.mappings,
            ocr,
            secondary_ocr,
        ) {
            Ok(true) => {},
            Ok(false) => {
                return InstructionResult::failure(
                    target.result_id.clone(),
                    InstructionStatus::NotFound,
                    "未能在角色列表中找到当前装备者。",
                    "The current owner was not found in the character list.",
                    None,
                )
            },
            Err(_) if ctrl.cancel_token().reason() == Some(yas::cancel::StopReason::UserAbort) => {
                return InstructionResult::failure(
                    target.result_id.clone(),
                    InstructionStatus::Aborted,
                    "用户已停止此装备操作。",
                    "This equip operation was stopped by the user.",
                    None,
                );
            },
            Err(e) => {
                return InstructionResult::failure(
                    target.result_id.clone(),
                    InstructionStatus::UiError,
                    "无法导航到当前装备者，因此未能卸下圣遗物。",
                    "Character roster navigation failed, so the artifact was not unequipped.",
                    Some(&e),
                )
            },
        }

        if let Err(e) = ui_actions::click_equipment_slot(ctrl, &target.artifact.slot_key) {
            log_warn!(
                "[equip_manager] 点击装备栏位失败: {}",
                "[equip_manager] click equipment slot failed: {}",
                e
            );
            return InstructionResult::failure(
                target.result_id.clone(),
                InstructionStatus::UiError,
                "无法打开目标圣遗物栏位，因此未能卸下圣遗物。",
                "The target artifact slot could not be opened, so the artifact was not unequipped.",
                Some(&e),
            );
        }

        if let Err(e) = ui_actions::click_unequip_button(ctrl) {
            log_warn!(
                "[equip_manager] 卸下操作失败: {}",
                "[equip_manager] unequip failed: {}",
                e
            );
            return InstructionResult::failure(
                target.result_id.clone(),
                InstructionStatus::UiError,
                "游戏中的卸下操作失败。请确认角色界面没有被其他弹窗遮挡。",
                "The in-game unequip action failed. Check that no other dialog is covering the character screen.",
                Some(&e),
            );
        }

        log_info!(
            "[equip_manager] 卸下成功: {} (from {})",
            "[equip_manager] unequip success: {} (from {})",
            target.result_id,
            current_owner
        );
        InstructionResult::outcome(target.result_id.clone(), InstructionStatus::Success)
    }
}

/// Analyze the set composition of equip targets for a character.
///
/// Returns:
/// - `flex_indices`: Indices of targets whose set appears only once (processed first,
///   each with its own temporary filter)
/// - `main_sets`: Sets with count > 1 (applied as a persistent multi-set filter last,
///   so the game remembers it)
///
/// Examples:
/// - (5)       → flex=[], main=[A]
/// - (4+1)     → flex=[idx of B], main=[A]
/// - (3+2)     → flex=[], main=[A,B]
/// - (2+2+1)   → flex=[idx of C], main=[A,B]
/// - (3+1+1)   → flex=[idx of B, idx of C], main=[A]
/// - (2+1+1+1) → flex=[idx of B,C,D], main=[A]
/// - (1+1+1+1+1) → flex=[all indices], main=[] (all processed one by one)
fn analyze_set_composition(targets: &[&EquipTarget]) -> (Vec<usize>, Vec<String>) {
    let mut set_counts: HashMap<&str, usize> = HashMap::new();
    for t in targets {
        *set_counts.entry(t.artifact.set_key.as_str()).or_insert(0) += 1;
    }

    // Main = sets with count > 1, flex = sets with count == 1
    let main_sets: Vec<String> = set_counts
        .iter()
        .filter(|(_, &v)| v > 1)
        .map(|(&k, _)| k.to_string())
        .collect();

    let flex_set_keys: Vec<&str> = set_counts
        .iter()
        .filter(|(_, &v)| v == 1)
        .map(|(&k, _)| k)
        .collect();

    // Collect indices of all flex targets
    let flex_indices: Vec<usize> = targets
        .iter()
        .enumerate()
        .filter(|(_, t)| flex_set_keys.contains(&t.artifact.set_key.as_str()))
        .map(|(i, _)| i)
        .collect();

    (flex_indices, main_sets)
}
