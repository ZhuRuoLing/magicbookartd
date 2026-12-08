PREFIX ?= /usr/local
BUILDDIR ?= ../target/share/locale
DOMAIN := magicbookartd
SIMPLIFIED := zh_CN zh_SG zh zh_Hans
TRADITIONAL := zh_TW zh_HK zh_MO zh_Hant
LOCALES := $(SIMPLIFIED) $(TRADITIONAL)
CATALOGS := $(foreach locale,$(LOCALES),$(BUILDDIR)/$(locale)/LC_MESSAGES/$(DOMAIN).mo)

.PHONY: all install
all: $(CATALOGS)

$(foreach locale,$(SIMPLIFIED),$(BUILDDIR)/$(locale)/LC_MESSAGES/$(DOMAIN).mo): zh_CN.po
$(foreach locale,$(TRADITIONAL),$(BUILDDIR)/$(locale)/LC_MESSAGES/$(DOMAIN).mo): zh_TW.po

$(CATALOGS):
	mkdir -p "$(dir $@)"
	msgfmt --check -o "$@" "$<"

install: all
	for locale in $(LOCALES); do \
		catalog="$$locale/LC_MESSAGES/$(DOMAIN).mo"; \
		install -Dm644 "$(BUILDDIR)/$$catalog" "$(DESTDIR)$(PREFIX)/share/locale/$$catalog" || exit; \
	done
