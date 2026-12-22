/* SPDX-License-Identifier: GPL-2.0-or-later */
/*
 * The STM32F103 registers that this firmware uses (addresses and bits
 * from the reference manual RM0008).
 */
#ifndef STM32F103_H
#define STM32F103_H

#include <stdint.h>

#define REG(addr) (*(volatile uint32_t *)(addr))

/* RCC */
#define RCC_BASE      0x40021000u
#define RCC_CR        REG(RCC_BASE + 0x00)
#define RCC_CFGR      REG(RCC_BASE + 0x04)
#define RCC_CIR       REG(RCC_BASE + 0x08)
#define RCC_APB2RSTR  REG(RCC_BASE + 0x0C)
#define RCC_APB1RSTR  REG(RCC_BASE + 0x10)
#define RCC_AHBENR    REG(RCC_BASE + 0x14)
#define RCC_APB2ENR   REG(RCC_BASE + 0x18)
#define RCC_APB1ENR   REG(RCC_BASE + 0x1C)

#define RCC_CR_HSION   (1u << 0)
#define RCC_CR_HSIRDY  (1u << 1)
#define RCC_CR_HSEON   (1u << 16)
#define RCC_CR_HSERDY  (1u << 17)
#define RCC_CR_PLLON   (1u << 24)
#define RCC_CR_PLLRDY  (1u << 25)

#define RCC_APB2_AFIO  (1u << 0)
#define RCC_APB2_IOPA  (1u << 2)
#define RCC_APB2_IOPB  (1u << 3)
#define RCC_APB2_IOPC  (1u << 4)
#define RCC_APB1_TIM2  (1u << 0)
#define RCC_APB1_TIM3  (1u << 1)
#define RCC_APB1_TIM4  (1u << 2)
#define RCC_APB1_WWDG  (1u << 11)
#define RCC_APB1_I2C1  (1u << 21)

/* Flash */
#define FLASH_ACR     REG(0x40022000u)

/* GPIO */
#define GPIOA_BASE    0x40010800u
#define GPIOB_BASE    0x40010C00u
#define GPIO_CRL(b)   REG((b) + 0x00)
#define GPIO_CRH(b)   REG((b) + 0x04)
#define GPIO_IDR(b)   REG((b) + 0x08)
#define GPIO_ODR(b)   REG((b) + 0x0C)
#define GPIO_BSRR(b)  REG((b) + 0x10)
#define GPIO_BRR(b)   REG((b) + 0x14)

/* Pin modes (4 bits per pin in CRL/CRH) */
#define PIN_IN_FLOAT   0x4u
#define PIN_OUT_PP_2   0x2u
#define PIN_OUT_PP_50  0x3u
#define PIN_OUT_OD_50  0x7u
#define PIN_AF_PP_50   0xBu
#define PIN_AF_OD_50   0xFu

/* General purpose timers TIM2, TIM3, TIM4 */
#define TIM2_BASE     0x40000000u
#define TIM3_BASE     0x40000400u
#define TIM4_BASE     0x40000800u
#define TIM_CR1(t)    REG((t) + 0x00)
#define TIM_CR2(t)    REG((t) + 0x04)
#define TIM_SMCR(t)   REG((t) + 0x08)
#define TIM_DIER(t)   REG((t) + 0x0C)
#define TIM_SR(t)     REG((t) + 0x10)
#define TIM_EGR(t)    REG((t) + 0x14)
#define TIM_CCMR1(t)  REG((t) + 0x18)
#define TIM_CCMR2(t)  REG((t) + 0x1C)
#define TIM_CCER(t)   REG((t) + 0x20)
#define TIM_CNT(t)    REG((t) + 0x24)
#define TIM_PSC(t)    REG((t) + 0x28)
#define TIM_ARR(t)    REG((t) + 0x2C)
#define TIM_CCR1(t)   REG((t) + 0x34)
#define TIM_CCR3(t)   REG((t) + 0x3C)

#define TIM_CR1_CEN   (1u << 0)
#define TIM_CR1_URS   (1u << 2)
#define TIM_CR1_ARPE  (1u << 7)
#define TIM_SR_UIF    (1u << 0)
#define TIM_SR_CC1IF  (1u << 1)
#define TIM_SR_CC3IF  (1u << 3)
#define TIM_SR_CC3OF  (1u << 11)
#define TIM_DIER_UIE  (1u << 0)
#define TIM_DIER_CC1IE (1u << 1)
#define TIM_DIER_CC3IE (1u << 3)
#define TIM_EGR_UG    (1u << 0)
#define TIM_CCER_CC1E (1u << 0)
#define TIM_CCER_CC1P (1u << 1)
#define TIM_CCER_CC3E (1u << 8)
#define TIM_CCER_CC3P (1u << 9)

/* I2C1 */
#define I2C1_BASE     0x40005400u
#define I2C_CR1       REG(I2C1_BASE + 0x00)
#define I2C_CR2       REG(I2C1_BASE + 0x04)
#define I2C_OAR1      REG(I2C1_BASE + 0x08)
#define I2C_DR        REG(I2C1_BASE + 0x10)
#define I2C_SR1       REG(I2C1_BASE + 0x14)
#define I2C_SR2       REG(I2C1_BASE + 0x18)

#define I2C_CR1_PE     (1u << 0)
#define I2C_CR1_ACK    (1u << 10)
#define I2C_CR1_SWRST  (1u << 15)
#define I2C_CR2_ITERREN (1u << 8)
#define I2C_CR2_ITEVTEN (1u << 9)
#define I2C_CR2_ITBUFEN (1u << 10)
#define I2C_SR1_ADDR   (1u << 1)
#define I2C_SR1_BTF    (1u << 2)
#define I2C_SR1_STOPF  (1u << 4)
#define I2C_SR1_RXNE   (1u << 6)
#define I2C_SR1_TXE    (1u << 7)
#define I2C_SR1_BERR   (1u << 8)
#define I2C_SR1_ARLO   (1u << 9)
#define I2C_SR1_AF     (1u << 10)
#define I2C_SR1_OVR    (1u << 11)
#define I2C_SR2_TRA    (1u << 2)

/* Window watchdog */
#define WWDG_CR       REG(0x40002C00u)
#define WWDG_CFR      REG(0x40002C04u)

/* Independent watchdog (40 kHz LSI) */
#define IWDG_KR       REG(0x40003000u)
#define IWDG_PR       REG(0x40003004u)
#define IWDG_RLR      REG(0x40003008u)

/* Cortex-M3 */
#define SCB_VTOR      REG(0xE000ED08u)
#define SCB_AIRCR     REG(0xE000ED0Cu)
#define SCB_SHPR3     REG(0xE000ED20u)
#define SYST_CSR      REG(0xE000E010u)
#define SYST_RVR      REG(0xE000E014u)
#define SYST_CVR      REG(0xE000E018u)
#define NVIC_ISER(n)  REG(0xE000E100u + 4 * (n))
#define NVIC_ICER(n)  REG(0xE000E180u + 4 * (n))
#define NVIC_IPR8(n)  (*(volatile uint8_t *)(0xE000E400u + (n)))

/* Interrupt numbers */
#define IRQ_TIM2      28
#define IRQ_TIM3      29
#define IRQ_TIM4      30
#define IRQ_I2C1_EV   31
#define IRQ_I2C1_ER   32

static inline void irq_enable(int n) { NVIC_ISER(n / 32) = 1u << (n % 32); }
/* Priority 0 is the highest. The STM32F1 uses the top 4 bits. */
static inline void irq_priority(int n, uint8_t prio) { NVIC_IPR8(n) = prio; }
static inline void irq_disable(int n) { NVIC_ICER(n / 32) = 1u << (n % 32); }
static inline void irq_off(void) { __asm__ volatile("cpsid i" ::: "memory"); }
static inline void irq_on(void) { __asm__ volatile("cpsie i" ::: "memory"); }
/* The stock loader starts the app with BASEPRI 0xF0, which masks the
 * interrupts of the lowest priority (SysTick). */
static inline void basepri_clear(void) { __asm__ volatile("msr basepri, %0" : : "r"(0u) : "memory"); }

#endif
