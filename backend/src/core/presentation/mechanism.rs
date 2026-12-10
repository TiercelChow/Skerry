use super::*;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PresentationStateChange {
    pub before: PresentationStatePanel,
    pub after: PresentationStatePanel,
    pub change: String,
    pub effect: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PresentationStatePanel {
    pub title: String,
    pub points: Vec<String>,
}

/// Ordinal columns show dependency and possible overlap, never durations.
/// A work block spanning two columns does not assert twice the runtime.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PresentationTimeline {
    pub context: String,
    pub columns: Vec<String>,
    pub lanes: Vec<PresentationTimelineLane>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PresentationTimelineLane {
    pub label: String,
    pub blocks: Vec<PresentationTimelineBlock>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct PresentationTimelineBlock {
    pub start: usize,
    pub span: usize,
    pub label: String,
    pub kind: TimelineBlockKind,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum TimelineBlockKind {
    Work,
    Wait,
}

pub(super) fn validate_mechanism(
    field: &str,
    slide: &PresentationSlide,
) -> Result<(), SkerryError> {
    if slide.layout == PresentationLayout::StateChange {
        let change = slide
            .state_change
            .as_ref()
            .ok_or_else(|| validation_error(&format!("{field}.state_change 不能为空")))?;
        for (side, panel) in [("before", &change.before), ("after", &change.after)] {
            validate_text(
                &format!("{field}.state_change.{side}.title"),
                &panel.title,
                40,
                false,
            )?;
            if !(1..=3).contains(&panel.points.len()) {
                return Err(validation_error(&format!(
                    "{field}.state_change.{side}.points 需要一到三条状态描述"
                )));
            }
            for (index, point) in panel.points.iter().enumerate() {
                validate_text(
                    &format!("{field}.state_change.{side}.points[{index}]"),
                    point,
                    100,
                    false,
                )?;
            }
        }
        if change.before == change.after {
            return Err(validation_error(&format!(
                "{field}.state_change 前后状态相同，无法解释改变"
            )));
        }
        validate_text(
            &format!("{field}.state_change.change"),
            &change.change,
            100,
            false,
        )?;
        validate_text(
            &format!("{field}.state_change.effect"),
            &change.effect,
            120,
            false,
        )?;
    } else {
        let timeline = slide
            .timeline
            .as_ref()
            .ok_or_else(|| validation_error(&format!("{field}.timeline 不能为空")))?;
        validate_text(
            &format!("{field}.timeline.context"),
            &timeline.context,
            100,
            false,
        )?;
        if !(2..=6).contains(&timeline.columns.len()) || !(2..=4).contains(&timeline.lanes.len()) {
            return Err(validation_error(&format!(
                "{field}.timeline 需要二到六列顺序阶段、二到四条资源泳道"
            )));
        }
        for (index, column) in timeline.columns.iter().enumerate() {
            validate_text(
                &format!("{field}.timeline.columns[{index}]"),
                column,
                20,
                false,
            )?;
        }
        let mut labels = HashSet::new();
        let mut work = false;
        for (lane_index, lane) in timeline.lanes.iter().enumerate() {
            let name = format!("{field}.timeline.lanes[{lane_index}]");
            validate_text(&format!("{name}.label"), &lane.label, 24, false)?;
            if !labels.insert(heading_identity(&lane.label)) {
                return Err(validation_error(&format!("{name}.label 与其他泳道重复")));
            }
            if !(1..=6).contains(&lane.blocks.len()) {
                return Err(validation_error(&format!(
                    "{name}.blocks 需要一到六个工作或等待块"
                )));
            }
            let mut previous_end = 0;
            for (block_index, block) in lane.blocks.iter().enumerate() {
                let name = format!("{name}.blocks[{block_index}]");
                validate_text(&format!("{name}.label"), &block.label, 48, false)?;
                let end = block
                    .start
                    .checked_add(block.span)
                    .filter(|end| block.span > 0 && *end <= timeline.columns.len())
                    .ok_or_else(|| validation_error(&format!("{name} 超出顺序阶段范围")))?;
                if block.start < previous_end {
                    return Err(validation_error(&format!(
                        "{name} 与同一泳道的前一块重叠或次序颠倒"
                    )));
                }
                previous_end = end;
                work |= block.kind == TimelineBlockKind::Work;
            }
        }
        if !work {
            return Err(validation_error(&format!(
                "{field}.timeline 只有等待，缺少需要解释的工作"
            )));
        }
    }
    Ok(())
}

pub(super) fn extend_text_fields<'a>(slide: &'a PresentationSlide, values: &mut Vec<&'a str>) {
    if let Some(change) = &slide.state_change {
        values.extend([
            change.before.title.as_str(),
            change.after.title.as_str(),
            change.change.as_str(),
            change.effect.as_str(),
        ]);
        values.extend(
            change
                .before
                .points
                .iter()
                .chain(&change.after.points)
                .map(String::as_str),
        );
    }
    if let Some(timeline) = &slide.timeline {
        values.push(&timeline.context);
        values.extend(timeline.columns.iter().map(String::as_str));
        for lane in &timeline.lanes {
            values.push(&lane.label);
            values.extend(lane.blocks.iter().map(|block| block.label.as_str()));
        }
    }
}

pub(super) fn render_state_change(
    out: &mut Vec<SlideShape>,
    slide: &PresentationSlide,
    p: &Palette,
) {
    let Some(change) = &slide.state_change else {
        return;
    };
    out.push(text_box(
        4,
        "状态改变结论",
        760_000,
        1_490_000,
        10_500_000,
        600_000,
        &slide.takeaway,
        1_800,
        p.muted,
        false,
        "l",
    ));
    for (index, (label, x, panel)) in [
        ("改变前", 760_000, &change.before),
        ("改变后", 6_560_000, &change.after),
    ]
    .into_iter()
    .enumerate()
    {
        let id = 10 + index * 4;
        let accent = if index == 0 { p.accent_two } else { p.accent };
        out.push(shape(
            id,
            label,
            "roundRect",
            x,
            2_230_000,
            4_650_000,
            2_150_000,
            p.accent_soft,
            p.accent_soft,
        ));
        out.push(text_box(
            id + 1,
            "状态标签",
            x + 230_000,
            2_400_000,
            4_170_000,
            300_000,
            label,
            1_500,
            accent,
            true,
            "l",
        ));
        out.push(text_box(
            id + 2,
            "状态标题",
            x + 230_000,
            2_830_000,
            4_170_000,
            560_000,
            &panel.title,
            2_000,
            p.text,
            true,
            "l",
        ));
        out.push(bullet_box(
            id + 3,
            "状态解释",
            x + 230_000,
            3_470_000,
            4_170_000,
            900_000,
            &panel.points,
            1_800,
            p.text,
        ));
    }
    out.push(shape(
        20,
        "状态变换箭头",
        "rightArrow",
        5_620_000,
        3_090_000,
        650_000,
        350_000,
        p.accent,
        p.accent,
    ));
    out.push(text_box(
        21,
        "机制改变",
        760_000,
        4_610_000,
        10_500_000,
        520_000,
        &format!("改变：{}", change.change),
        1_800,
        p.text,
        true,
        "l",
    ));
    out.push(text_box(
        22,
        "成本变化",
        760_000,
        5_210_000,
        10_500_000,
        650_000,
        &format!("影响：{}", change.effect),
        1_800,
        p.muted,
        false,
        "l",
    ));
}

pub(super) fn render_timeline(out: &mut Vec<SlideShape>, slide: &PresentationSlide, p: &Palette) {
    let Some(timeline) = &slide.timeline else {
        return;
    };
    out.push(text_box(
        4,
        "时序结论",
        760_000,
        1_490_000,
        10_500_000,
        600_000,
        &slide.takeaway,
        1_800,
        p.muted,
        false,
        "l",
    ));
    let start_x = 2_560_000;
    let width = 8_650_000 / timeline.columns.len().max(1);
    out.push(text_box(
        9,
        "横轴含义",
        760_000,
        2_100_000,
        1_620_000,
        530_000,
        "示意阶段\n非耗时刻度",
        1_450,
        p.muted,
        false,
        "l",
    ));
    for (index, column) in timeline.columns.iter().enumerate() {
        out.push(text_box(
            10 + index,
            "顺序阶段",
            start_x + index * width,
            2_100_000,
            width - 70_000,
            400_000,
            column,
            1_650,
            p.muted,
            true,
            "ctr",
        ));
    }
    let row_height = 2_960_000 / timeline.lanes.len().max(1);
    for (index, lane) in timeline.lanes.iter().enumerate() {
        let y = 2_700_000 + index * row_height;
        // Content objects live outside the common footer/page IDs (90/99).
        let id = 200 + index * 20;
        out.push(text_box(
            id,
            "资源泳道",
            760_000,
            y + 40_000,
            1_620_000,
            row_height - 200_000,
            &lane.label,
            1_800,
            p.text,
            true,
            "l",
        ));
        out.push(shape(
            id + 1,
            "泳道底轨",
            "rect",
            start_x,
            y,
            8_650_000,
            row_height - 150_000,
            p.background,
            p.accent_soft,
        ));
        for (block_index, block) in lane.blocks.iter().enumerate() {
            let x = start_x + block.start * width;
            let block_width = block.span * width - 100_000;
            let (name, fill, text) = match block.kind {
                TimelineBlockKind::Work => ("泳道工作", p.accent, p.inverse),
                TimelineBlockKind::Wait => ("泳道等待", p.accent_soft, p.muted),
            };
            let block_id = id + 2 + block_index * 2;
            out.push(shape(
                block_id,
                name,
                "roundRect",
                x,
                y + 40_000,
                block_width,
                row_height - 230_000,
                fill,
                fill,
            ));
            out.push(text_box(
                block_id + 1,
                name,
                x + 100_000,
                y + 70_000,
                block_width.saturating_sub(200_000),
                row_height - 290_000,
                &block.label,
                1_700,
                text,
                true,
                "ctr",
            ));
        }
    }
    out.push(text_box(
        350,
        "时序示意口径",
        760_000,
        5_690_000,
        10_500_000,
        450_000,
        &timeline.context,
        1_600,
        p.muted,
        false,
        "l",
    ));
}
