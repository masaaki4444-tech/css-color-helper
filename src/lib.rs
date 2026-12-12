#![feature(proc_macro_hygiene)]

use std::sync::atomic::{AtomicU8, AtomicBool, Ordering};
use smash::app::lua_bind::*;
use smash::lib::lua_const::*;
use smashline::*;
use skyline::nn::hid::{
    NpadHandheldState, NpadFullKeyState, NpadJoyDualState,
    GetNpadFullKeyState, GetNpadHandheldState, GetNpadJoyDualState,
};

// Switch NpadButtons ビットマスク定数
const BTN_L: u64 = 1 << 6;
const BTN_R: u64 = 1 << 7;
const BTN_ZL: u64 = 1 << 8;
const BTN_ZR: u64 = 1 << 9;

static LAST_SKIN: [AtomicU8; 8] = [
    AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255),
    AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255), AtomicU8::new(255),
];

static RESTORE_FLAG: [AtomicBool; 8] = [
    AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false),
    AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false), AtomicBool::new(false),
];

static IN_BATTLE: AtomicBool = AtomicBool::new(false);

// 残りフレーム数（1回のR入力 = 4フレーム周期：2フレームON + 2フレームOFF）
static R_FRAMES: [AtomicU16; 8] = [
    AtomicU16::new(0), AtomicU16::new(0), AtomicU16::new(0), AtomicU16::new(0),
    AtomicU16::new(0), AtomicU16::new(0), AtomicU16::new(0), AtomicU16::new(0),
];
use std::sync::atomic::AtomicU16;

// CSS読み込み待機フレーム（対戦終了後の画面暗転対策）
static WAIT_FRAMES: [AtomicU16; 8] = [
    AtomicU16::new(0), AtomicU16::new(0), AtomicU16::new(0), AtomicU16::new(0),
    AtomicU16::new(0), AtomicU16::new(0), AtomicU16::new(0), AtomicU16::new(0),
];

static mut LAST_PAD: [u64; 8] = [0; 8];

unsafe extern "C" fn record_skin(fighter: &mut L2CFighterCommon) {
    IN_BATTLE.store(true, Ordering::Relaxed);
    let slot = WorkModule::get_int(
        fighter.module_accessor,
        *FIGHTER_INSTANCE_WORK_ID_INT_ENTRY_ID,
    ) as usize;

    if slot < 8 {
        let skin = WorkModule::get_int(
            fighter.module_accessor,
            *FIGHTER_INSTANCE_WORK_ID_INT_COLOR,
        ) as u8;

        LAST_SKIN[slot].store(skin, Ordering::Relaxed);
        RESTORE_FLAG[slot].store(true, Ordering::Relaxed);
    }
}

/// 共通のボタン処理ロジック（GCコン・プロコン・携帯モード共通）
unsafe fn process_buttons(id: u32, buttons: &mut u64) {
    let p = id as usize;
    if p >= 8 {
        return;
    }

    let now = *buttons;
    let edge = now & !LAST_PAD[p];
    LAST_PAD[p] = now;

    // 対戦中はスキップ・復元を無効化
    if IN_BATTLE.swap(false, Ordering::Relaxed) {
        return;
    }

    // 対戦終了後、CSSに戻った直後の自動復元セット
    if RESTORE_FLAG[p].load(Ordering::Relaxed) {
        let saved = LAST_SKIN[p].load(Ordering::Relaxed);
        if saved != 255 && saved > 0 {
            // CSK Collection とキャラ引き継ぎの完了を約45フレーム（0.75秒）待機
            WAIT_FRAMES[p].store(45, Ordering::Relaxed);
            // 1回あたり4フレーム周期で saved 回分の R 入力を予約
            R_FRAMES[p].store((saved as u16) * 4, Ordering::Relaxed);
        }
        RESTORE_FLAG[p].store(false, Ordering::Relaxed);
    }

    // 待機カウントダウン中は何もしない
    let wait = WAIT_FRAMES[p].load(Ordering::Relaxed);
    if wait > 0 {
        WAIT_FRAMES[p].store(wait - 1, Ordering::Relaxed);
        return;
    }

    // GCコンのZボタン（ZR または ZL）を押した瞬間 → 8回分のR入力（32フレーム）を追加
    let jump_btn = BTN_ZR | BTN_ZL;
    if (edge & jump_btn) != 0 {
        let cur = R_FRAMES[p].load(Ordering::Relaxed);
        R_FRAMES[p].store(cur.saturating_add(32), Ordering::Relaxed);
    }

    // 予約された R 入力を「2フレームON・2フレームOFF」で確実に送信
    let rem = R_FRAMES[p].load(Ordering::Relaxed);
    if rem > 0 {
        if (rem % 4) >= 2 {
            *buttons |= BTN_R;
        } else {
            *buttons &= !BTN_R;
        }
        R_FRAMES[p].store(rem - 1, Ordering::Relaxed);
    }
}

#[skyline::hook(replace = GetNpadFullKeyState)]
unsafe fn hook_fullkey(out_state: *mut NpadFullKeyState, id: &u32) {
    original!()(out_state, id);
    if !out_state.is_null() {
        process_buttons(*id, &mut (*out_state).Buttons);
    }
}

#[skyline::hook(replace = GetNpadHandheldState)]
unsafe fn hook_handheld(out_state: *mut NpadHandheldState, id: &u32) {
    original!()(out_state, id);
    if !out_state.is_null() {
        process_buttons(*id, &mut (*out_state).Buttons);
    }
}

#[skyline::hook(replace = GetNpadJoyDualState)]
unsafe fn hook_joydual(out_state: *mut NpadJoyDualState, id: &u32) {
    original!()(out_state, id);
    if !out_state.is_null() {
        process_buttons(*id, &mut (*out_state).Buttons);
    }
}

#[skyline::main(name = "css_color_helper")]
pub fn main() {
    println!("[css_color_helper] Loaded with FullKey/Handheld/JoyDual hooks!");
    Agent::new("fighter")
        .on_line(Main, record_skin)
        .install();
    skyline::install_hook!(hook_fullkey, hook_handheld, hook_joydual);
}
