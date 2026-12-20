/* SPDX-License-Identifier: GPL-2.0-or-later */
/* A simulated STM32F103xB flash for the host tests. */
#ifndef FLASHSIM_H
#define FLASHSIM_H

#include <stdint.h>

#define SIM_BASE 0x08000000u
#define SIM_SIZE 0x20000u

extern uint8_t sim_flash[SIM_SIZE];
extern int sim_writes, sim_erases, sim_kicks;
/* Flash operations until the power goes (-1: no limit). After that, all
 * operations fail and change nothing. */
extern int sim_ops_left;
/* The operation that the power cut stops does part of its work: some
 * bits of a page erased, or some bits of a word written. */
extern int sim_partial;

void sim_reset(void);   /* all erased, counters 0, no limit */
uint8_t *sim_at(uint32_t addr);

#endif
