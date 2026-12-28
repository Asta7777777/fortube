# Cross-build on Linux with MinGW-w64. Native Windows builds use build.ps1.
CXXWIN ?= x86_64-w64-mingw32-g++
WINDRES ?= x86_64-w64-mingw32-windres
VER := $(shell cat VERSION)
CXXFLAGS := -std=c++17 -Os -Wall -Wextra -municode -static -ffunction-sections -fdata-sections -finput-charset=UTF-8 -Iout
LDFLAGS := -Wl,--gc-sections,--nxcompat,--dynamicbase,--high-entropy-va,--no-insert-timestamp -lgdiplus -lwinhttp -lbcrypt -lole32 -luuid -lpdh -lpsapi -lwintrust -lshell32 -ladvapi32 -luser32 -lgdi32
all: out/ForTube.exe
out/version.h: VERSION
	mkdir -p out
	printf '#define FT_VERSION "%s"\n#define FT_VERSION_W L"%s"\n#define FT_DIGITS %s,0\n' "$(VER)" "$(VER)" "$(subst .,$(comma),$(VER))" > $@
comma := ,
out/ForTube.res: src/ForTube.rc src/ForTube.manifest assets/ForTube.ico out/version.h
	$(WINDRES) --preprocessor=$(CXXWIN) --preprocessor-arg=-E --preprocessor-arg=-xc --preprocessor-arg=-DRC_INVOKED -Iout -I. $< -O coff -o $@
out/ForTube.exe: $(wildcard src/*) out/ForTube.res
	$(CXXWIN) $(CXXFLAGS) -mwindows -s src/main.cpp out/ForTube.res -o $@ $(LDFLAGS)
	cd out && sha256sum ForTube.exe > SHA256SUMS.txt
out/check.exe: tests/windows.cpp $(wildcard src/*.hpp) out/version.h
	$(CXXWIN) $(CXXFLAGS) -s $< -o $@ $(LDFLAGS)
test:
	mkdir -p out
	g++ -std=c++17 -Wall -Wextra -Werror tests/model.cpp -o out/model && ./out/model
preview:
	mkdir -p out
	g++ -std=c++17 tests/render.cpp -o out/render && ./out/render > docs/review.svg
.PHONY: all test preview
