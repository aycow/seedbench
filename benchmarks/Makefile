LIBDAISY_DIR = ../.deps/libDaisy
SYSTEM_FILES_DIR = $(LIBDAISY_DIR)/core
APP_TYPE = BOOT_NONE
CPP_SOURCES = $(TARGET).cpp
ifneq ($(filter stereo-%,$(TARGET)),)
CPP_SOURCES = stereo.cpp
C_DEFS = -DAUDIO_RATE=$(word 2,$(subst -, ,$(TARGET))) -DFRAMES=$(word 3,$(subst -, ,$(TARGET)))
endif
ifeq ($(TARGET),overload)
CPP_SOURCES = dsp.cpp
C_DEFS = -DLONG_CASCADE
endif
include $(SYSTEM_FILES_DIR)/Makefile

# Distributed demos never configure USB. Leave these three OTG vectors on
# the startup default handler so unused host/device libraries can be collected.
# A historical build with M24_NO_USB=0 must use a separate clean build folder.
M24_NO_USB ?= 1
ifeq ($(M24_NO_USB),1)
LDFLAGS += -Wl,--defsym=OTG_HS_IRQHandler=Default_Handler,--defsym=OTG_HS_EP1_IN_IRQHandler=Default_Handler,--defsym=OTG_HS_EP1_OUT_IRQHandler=Default_Handler
endif
