// SPDX-License-Identifier: GPL-2.0-or-later
/* Host test of the link, packet, transmit and key code. */
#include <stdio.h>
#include <string.h>
#include <stdint.h>

#include "../src/link.h"
#include "../src/proto.h"
#include "vectors.h"

static int fails;

#define CHECK(cond) do { \
	if (!(cond)) { printf("FAIL %s:%d: %s\n", __FILE__, __LINE__, #cond); fails++; } \
} while (0)

/* ---- hardware stubs ---- */
static int busy, loader, resets, started;
static uint8_t sent[64][48];
static int sent_n[64], nsent;

int hw_tx_busy(void) { return busy; }
void hw_tx_start(struct irtx_seq *seq, const struct irtx_code *c, int mark_low)
{
	(void)seq; (void)c; (void)mark_low;
	started++;
	busy = 1;
}
void hw_enter_loader(void) { loader++; }
void hw_reset(void) { resets++; }
int hw_send(const uint8_t *b, int n)
{
	if (nsent < 64) {
		memcpy(sent[nsent], b, (size_t)n);
		sent_n[nsent++] = n;
	}
	return 1;
}

static int hex(const char *s, uint8_t *out)
{
	int n = 0;
	unsigned v;

	while (*s && sscanf(s, "%2x", &v) == 1) {
		out[n++] = (uint8_t)v;
		s += 2;
	}
	return n;
}

static void reset_log(void) { nsent = 0; }

/* Runs a sequence to its end (or `max` steps). */
static int run(struct irtx_seq *s, uint16_t *out, int max)
{
	int n = 0;
	uint16_t d;

	while (n < max && (d = irtx_seq_next(s)) != 0)
		out[n++] = d;
	return n;
}

static void test_link(void)
{
	static const uint8_t pkt[] = { 0x02, 0x04, 0x09, 0x78, 0x09, 0x92 };
	struct packet p;
	int i;

	link_reset();
	CHECK(link_i2c_read_byte() == 0x00);      /* nothing pending */
	CHECK(link_send(pkt, sizeof(pkt)));
	CHECK(link_poll() == 1);                  /* pulse the line */
	CHECK(link_poll() == 0);
	/* read 1: ID LEN, and one byte preloaded into DR */
	CHECK(link_i2c_read_byte() == 0x02);
	CHECK(link_i2c_read_byte() == 0x04);
	CHECK(link_i2c_read_byte() == 0x09);
	link_i2c_read_end(1);
	CHECK(link_tx_pending());
	/* read 2: LEN bytes, from byte 2 */
	CHECK(link_i2c_read_byte() == 0x09);
	CHECK(link_i2c_read_byte() == 0x78);
	CHECK(link_i2c_read_byte() == 0x09);
	CHECK(link_i2c_read_byte() == 0x92);
	CHECK(link_i2c_read_byte() == 0x00);      /* preload past the end */
	link_i2c_read_end(1);
	CHECK(!link_tx_pending());

	/* a write: one packet, LEN + 2 bytes */
	link_i2c_write_start();
	for (i = 0; i < 4; i++)
		link_i2c_write_byte((uint8_t[]){ 0xF0, 0x02, 0x03, 0x01 }[i]);
	link_i2c_write_end();
	CHECK(link_receive(&p) && p.n == 4 && p.b[2] == 0x03);
	/* a write with a wrong length is dropped */
	link_i2c_write_start();
	link_i2c_write_byte(0xF0);
	link_i2c_write_byte(0x05);
	link_i2c_write_byte(0x03);
	link_i2c_write_end();
	CHECK(!link_receive(&p));
}

static void test_identify_and_loader(struct proto *pr)
{
	uint8_t want[40];
	int n = hex("021F050000495243"
		    "6F6E74726F6C6C6572205B76312E323435362E30303034325D", want);
	int i;

	reset_log();
	proto_packet(pr, (const uint8_t[]){ 0xF0, 0x02, 0x03, 0x01 }, 4, 0);
	CHECK(nsent == 1 && sent_n[0] == n && !memcmp(sent[0], want, (size_t)n));

	proto_packet(pr, (const uint8_t[]){ 0xF0, 0x02, 0x04, 0x04 }, 4, 0);
	CHECK(loader == 1);
	/* the loader-ready query must never get an answer */
	reset_log();
	proto_packet(pr, (const uint8_t[]){ 0xF0, 0x03, 0x04, 0x01, 0x00 }, 5, 0);
	proto_packet(pr, (const uint8_t[]){ 0xF0, 0x03, 0x04, 0x05, 0x00 }, 5, 0);
	for (i = 0; i < nsent; i++)
		CHECK(!(sent[i][2] == 0x04));
	CHECK(nsent == 0);
}

static void test_play(struct proto *pr)
{
	/* the NEC packet that switched a Topping, as c3hwd sends it */
	uint8_t b[300];
	uint16_t steps[600];
	int n = hex("113b16000000006922021700150040005600ab015605ee0e47430000"
		    "000100000001010101000101010000000001010000000101010000"
		    "010101054206", b);
	struct irtx_code c;
	struct irtx_seq s;
	int k;

	CHECK(irtx_parse_play(b, n, &c));
	CHECK(c.modulated && c.base_hz == 38095 && c.min_repeat == 1);
	CHECK(c.header == 68 && c.repeat == 4);
	CHECK(c.steps[0] == 342 && c.steps[1] == 171 && c.steps[2] == 21);
	CHECK(c.steps[68] == 342 && c.steps[69] == 86);

	/* a short press: play, then stop at once */
	irtx_seq_start(&s, &c);
	s.stop = 1;
	k = run(&s, steps, 600);
	CHECK(k == 72);
	/* held: repeats until stop */
	irtx_seq_start(&s, &c);
	k = run(&s, steps, 200);
	CHECK(k == 200 && irtx_seq_endless(&s));
	s.stop = 1;
	k = run(&s, steps, 600);
	CHECK(k <= 4);

	/* the RC5 packet of the DMPS3 loop test: no header, 12 pairs */
	n = hex("111b16000000006f000c13002000400cc0000010000000000001001002", b);
	CHECK(irtx_parse_play(b, n, &c));
	CHECK(c.header == 0 && c.repeat == 24 && c.base_hz == 36036);
	irtx_seq_start(&s, &c);
	s.stop = 1;
	CHECK(run(&s, steps, 600) == 24);

	/* busy: the play waits, and a stop before it started is kept */
	n = hex("113b16000000006922021700150040005600ab015605ee0e47430000"
		"000100000001010101000101010000000001010000000101010000"
		"010101054206", b);
	busy = 1;
	started = 0;
	proto_packet(pr, b, n, 0);
	proto_packet(pr, (const uint8_t[]){ 0x11, 0x03, 0x16, 0x00, 0x01 }, 5, 0);
	CHECK(pr->have_pending && pr->pending_stop && started == 0);
	busy = 0;
	proto_poll(pr, 0);
	CHECK(started == 1 && pr->seq.stop == 1);
	CHECK(run(&pr->seq, steps, 600) == 72);
	busy = 0;

	/* idle: plays at once */
	started = 0;
	proto_packet(pr, b, n, 0);
	CHECK(started == 1 && !pr->have_pending);
	busy = 0;
}

static void test_serial(struct proto *pr)
{
	/* 9600 8N1 "hello\r": bit time 208 ticks at 2 MHz, 50 idle bits */
	uint8_t b[32];
	int n = hex("110C16000300250068656C6C6F0D", b);

	busy = 0;
	started = 0;
	proto_packet(pr, b, n, 0);
	CHECK(pr->serial_on);
	proto_poll(pr, 0);
	CHECK(started == 1);
	CHECK(pr->active.base_hz == 2000000 && !pr->active.modulated);
	/* 'h' = 0x68: start + 0,0,0 = 4 bits low, 1, 0, 1 1, 0, then stop
	 * and idle: 51 bits */
	CHECK(pr->active.steps[0] == 4 * 208);
	CHECK(pr->active.steps[1] == 208);
	CHECK(pr->active.steps[2] == 208);
	CHECK(pr->active.steps[3] == 2 * 208);
	CHECK(pr->active.steps[4] == 208);
	CHECK(pr->active.steps[5] == 51 * 208);
	CHECK(pr->active.header % 2 == 0 && pr->active.repeat == 0);
	busy = 0;
	proto_poll(pr, 0);       /* all 6 bytes were one pass */
	CHECK(!pr->serial_on);
}

static const struct vector *find(const char *name)
{
	size_t i;

	for (i = 0; i < sizeof(vectors) / sizeof(vectors[0]); i++)
		if (!strcmp(vectors[i].name, name))
			return &vectors[i];
	return 0;
}

static void test_keys(void)
{
	struct irkeys k;
	const struct vector *nec = find("nec topping power (gap)");
	const struct vector *rep = find("nec repeat (clean)");
	const struct vector *rc5 = find("rc5 5/42 (clean)");
	uint8_t want[20];
	int n;

	CHECK(nec && rep && rc5);
	irkeys_init(&k);
	reset_log();
	irkeys_frame(&k, nec->t, nec->n, 1000, hw_send);
	n = hex("020D09790100200088001811EE18E7", want);
	CHECK(nsent == 1 && sent_n[0] == n && !memcmp(sent[0], want, (size_t)n));
	irkeys_frame(&k, rep->t, rep->n, 1108, hw_send);  /* held, < 480 ms */
	irkeys_tick(&k, 1200, hw_send);
	CHECK(nsent == 1);
	irkeys_frame(&k, rep->t, rep->n, 1500, hw_send);  /* held, >= 480 ms */
	CHECK(nsent == 2 && sent[1][3] == 0x79 && sent[1][5] == 1);
	irkeys_tick(&k, 1640, hw_send);
	CHECK(nsent == 2);
	irkeys_tick(&k, 1650, hw_send);                   /* 150 ms: release */
	CHECK(nsent == 3 && sent_n[2] == 6 && sent[2][3] == 0 && sent[2][1] == 4);

	/* RC5 keeps the stock report: 78 09 92 for 5/42 */
	reset_log();
	irkeys_frame(&k, rc5->t, rc5->n, 5000, hw_send);
	n = hex("020409780992", want);
	CHECK(nsent == 1 && sent_n[0] == n && !memcmp(sent[0], want, (size_t)n));

	/* raw mode: 67 NEC times in 4 parts of up to 17 */
	reset_log();
	k.raw = 1;
	irkeys_frame(&k, nec->t, nec->n, 9000, hw_send);
	CHECK(nsent == 4 + 1);
	CHECK(sent[0][3] == 0x7A && sent[0][5] == 0 && sent[0][6] == 0);
	CHECK(sent[3][3] == 0x7A && sent[3][5] == 3 && sent[3][6] == 1);
	CHECK(sent[0][1] + 2 <= 42);
	CHECK(sent[0][7] == 0x23 && sent[0][8] == 0x28); /* 9000 us */
}

static void test_c3(struct proto *pr)
{
	reset_log();
	proto_packet(pr, (const uint8_t[]){ 0x11, 0x04, 0x16, 0xC3, 0x12, 0x01 }, 6, 0);
	CHECK(pr->mark_low == 1);
	CHECK(nsent == 1 && sent[0][2] == 0x09 && sent[0][3] == 0x7F &&
	      sent[0][4] == 0x12 && sent[0][5] == 0x01);
	proto_packet(pr, (const uint8_t[]){ 0x11, 0x03, 0x16, 0xC3, 0x11 }, 5, 0);
	CHECK(nsent == 2 && sent[1][4] == 0x11 && sent[1][1] + 2 <= 42);
	proto_packet(pr, (const uint8_t[]){ 0x11, 0x04, 0x18, 0x07, 0x01 }, 5, 0);
	CHECK(nsent == 3 && sent[2][2] == 0x18 && sent[2][4] == 0x02);
}

int main(void)
{
	static struct proto pr;

	proto_init(&pr);
	test_link();
	test_identify_and_loader(&pr);
	test_play(&pr);
	test_serial(&pr);
	test_keys();
	test_c3(&pr);
	printf("%d checks failed\n", fails);
	return fails != 0;
}
