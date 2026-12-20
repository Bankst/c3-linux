/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The packets of the OUT MCU and what the IRC does with them, without
 * hardware access. The hardware side gives the hw_* functions.
 *
 * Packets from the OUT (byte 0 = ID, byte 1 = LEN, byte 2 = type):
 *   F0 02 03 01             identify: reply the stock version text
 *   F0 02 04 04             enter the loader (the OUT restores the stock
 *                           firmware this way, console IRPROG)
 *   xx LL 16 PORT 00 ...    IR play
 *   xx 03 16 PORT 01        IR stop
 *   xx LL 16 PORT 03 ...    1-way serial on the IR port
 *   xx LL 18 07 SS ...      internal control (01 heartbeat, 03/04 reports
 *                           off/on)
 *   xx LL 16 C3 SUB ...     c3-linux commands (the OUT forwards type 0x16
 *                           from Linux unchanged). Reply: type 0x09
 *                           `7F SUB ...`, which the OUT forwards to Linux.
 *                           The subs start at 0x11: the stock firmware
 *                           ignores them (it uses 0-4: play, stop, serial,
 *                           status), so no reply means stock firmware.
 *     SUB 11                info: `7F 11 <text>`
 *     SUB 12 P              gate level of a mark: 0 high (default), 1 low
 *     SUB 13 R              raw mode (learning) off/on
 *     SUB 14 E              key reports off/on
 *     SUB 15 BASE LEN CRC   update: start (32-bit little endian each).
 *                           Reply `7F 15 ST` (ST: UPD_* of slots.h)
 *     SUB 16 OFF DATA...    update: the next part (16-bit offset, an even
 *                           number of bytes). Reply `7F 16 ST NEXT(16)`
 *     SUB 17                update: check and commit. Reply `7F 17 ST`
 *     SUB 18                reset (after the reply was read)
 *     SUB 19                rollback: the other slot starts after a
 *                           reset (reset after the reply). `7F 19 ST`
 *     SUB 1A                slot status: `7F 1A RUN` and for slot A and
 *                           B: flags (SLOT_*), seq (16), tries
 *
 * The first packet from the OUT confirms a new image (slots.h). An update
 * with no packet for 5 s stops, and the key reports come back.
 */
#ifndef PROTO_H
#define PROTO_H

#include <stdint.h>

#include "irkeys.h"
#include "irtx.h"
#include "slots.h"

#define FW_INFO "c3-linux irc " FW_VERSION

struct proto {
	struct irtx_code active;
	struct irtx_code pending;
	uint8_t have_pending;
	uint8_t pending_stop;   /* a stop came before the code started */
	struct irtx_serial serial;
	uint8_t serial_on;
	struct irtx_seq seq;
	uint8_t mark_low;       /* gate level of a mark: 0 high, 1 low */
	struct irkeys keys;
	int8_t slot;            /* the running slot: 0 A, 1 B */
	uint8_t confirmed;
	struct upd upd;
	uint8_t updating, keys_saved;
	uint32_t upd_ms;        /* time of the last update packet */
	uint8_t reset_req;      /* reset when the link is idle */
};

/* Hardware side (main.c, or the host tests) */
int hw_tx_busy(void);
void hw_tx_start(struct irtx_seq *seq, const struct irtx_code *c,
		 int mark_low);
void hw_enter_loader(void);
void hw_reset(void);
int hw_send(const uint8_t *b, int n);

void proto_init(struct proto *p, int slot);
void proto_packet(struct proto *p, const uint8_t *b, int n, uint32_t now);
/* Call often: starts waiting codes and serial passes, ends held keys. */
void proto_poll(struct proto *p, uint32_t now);

#endif
