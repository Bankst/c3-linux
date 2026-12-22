/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The flash layout of the IR controller (STM32F103xB, 128 KiB, 1 KiB
 * pages):
 *
 *   0x08000000  stock loader (14 KiB), never written
 *   0x08003800  start stage (2 KiB): the stock loader starts it. It picks
 *               a slot and starts the app in it. Written only by SWD.
 *   0x08004000  slot A (48 KiB)
 *   0x08010000  slot B (48 KiB)
 *   0x0801C000  free
 *   0x0801FC00  settings page of the stock firmware, never written
 *
 * A slot holds an app image (linked for that slot) and, in its last page,
 * the state of the slot. An update writes the slot that does not run.
 */
#ifndef LAYOUT_H
#define LAYOUT_H

#define FLASH_PAGE      0x400u
#define STAGE_BASE      0x08003800u
#define STAGE_SIZE      0x800u
#define SLOT_A          0x08004000u
#define SLOT_B          0x08010000u
#define SLOT_SIZE       0xC000u
#define SLOT_STATE_OFF  (SLOT_SIZE - FLASH_PAGE)
#define IMG_MAX         SLOT_STATE_OFF
#define WRITE_START     SLOT_A        /* nothing below is ever written */
#define WRITE_END       0x0801C000u
#define STAGE_CRC_OFF   (STAGE_SIZE - 2)  /* loader CRC of the stage */
/* RAM 0x20000000-0x2000000F: the mode word of the stock loader ("UPG\0"
 * and others, then 0xF0). The links leave it out (stage.ld, app.ld). */
#define RAM_BASE        0x20000000u
#define RAM_SIZE        0x5000u

/* The image header follows the 59 vectors of the app. */
#define IMG_HDR_OFF     0xECu
#define IMG_MAGIC       0x52493343u   /* "C3IR" */
#define IMG_CRC_OFF     (IMG_HDR_OFF + 12)
#define IMG_MIN         0x10Cu

/* Boots of an unconfirmed image before the stage gives up on it. */
#define SLOT_TRIES      3

#endif
