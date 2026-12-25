TARGET = diagnostic
LIBDAISY_DIR = ../../../.deps/libDaisy
SYSTEM_FILES_DIR = $(LIBDAISY_DIR)/core
APP_TYPE = BOOT_NONE
CPP_SOURCES = main.cpp
include $(SYSTEM_FILES_DIR)/Makefile

# Use startup defaults for unused USB vectors.
LDFLAGS += -Wl,--defsym=OTG_HS_IRQHandler=Default_Handler,--defsym=OTG_HS_EP1_IN_IRQHandler=Default_Handler,--defsym=OTG_HS_EP1_OUT_IRQHandler=Default_Handler
