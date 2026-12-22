# SPDX-License-Identifier: GPL-2.0-or-later
# IR controller firmware. Build on the build host:
#   make test     host tests of the portable code
#   make fw       out/stage.bin (0x08003800), out/irc-a.bin (slot A),
#                 out/irc-b.bin (slot B), out/irc-swd.bin (first load by
#                 SWD: stage and slot A), then a check of irc-swd.bin
CC_HOST ?= gcc
CC_ARM ?= arm-none-eabi-gcc
OBJCOPY ?= arm-none-eabi-objcopy
PORTABLE = src/irdecode.c src/link.c src/proto.c src/irtx.c src/irkeys.c \
	src/slots.c
ARM_FLAGS = -mcpu=cortex-m3 -mthumb -Os -std=c99 -Wall -Wextra -Werror \
	-ffunction-sections -fdata-sections -ffreestanding -g
ARM_LINK = -nostdlib -Wl,--gc-sections
HOST_FLAGS = -std=c99 -Wall -Wextra -Werror -O2

all: test fw

test/vectors.h: test/vectors.py
	python3 test/vectors.py > $@

test: test/vectors.h
	mkdir -p out
	$(CC_HOST) $(HOST_FLAGS) -o out/test_decode test/test_decode.c src/irdecode.c
	$(CC_HOST) $(HOST_FLAGS) -o out/test_proto test/test_proto.c \
		test/flashsim.c $(PORTABLE)
	$(CC_HOST) $(HOST_FLAGS) -o out/test_slots test/test_slots.c \
		test/flashsim.c src/slots.c
	out/test_decode | tail -1
	out/test_proto
	out/test_slots

# app SLOT BASE: out/irc-SLOT.bin linked for the slot at BASE
define app
	$(CC_ARM) -E -P -x c -DSLOT_BASE=$(2) src/app.ld -o out/app-$(1).ld
	$(CC_ARM) $(ARM_FLAGS) -DSLOT_BASE=$(2)u $(ARM_LINK) -T out/app-$(1).ld \
		-Wl,-Map=out/irc-$(1).map -o out/irc-$(1).elf src/startup.c \
		src/main.c src/flash.c $(PORTABLE) -lgcc
	$(OBJCOPY) -O binary out/irc-$(1).elf out/irc-$(1).bin
	python3 tools/mkimage.py fix out/irc-$(1).bin $(2)
endef

fw:
	mkdir -p out
	$(CC_ARM) $(ARM_FLAGS) $(ARM_LINK) -T src/stage.ld -Wl,-Map=out/stage.map \
		-o out/stage.elf src/stage.c src/slots.c src/flash.c -lgcc
	$(OBJCOPY) -O binary out/stage.elf out/stage.bin
	$(call app,a,0x08004000)
	$(call app,b,0x08010000)
	python3 tools/mkimage.py swd out/stage.bin out/irc-a.bin out/irc-swd.bin
	python3 tools/mkimage.py check out/irc-swd.bin
	arm-none-eabi-size out/stage.elf out/irc-a.elf out/irc-b.elf
	$(CC_HOST) $(HOST_FLAGS) -o out/test_slots test/test_slots.c \
		test/flashsim.c src/slots.c
	out/test_slots out/irc-swd.bin out/irc-b.bin

clean:
	rm -rf out

.PHONY: all test fw clean
