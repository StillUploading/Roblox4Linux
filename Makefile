.PHONY: build test prepare report preflight clean

build:
	cargo build --release

test:
	cargo test --workspace
	./target/release/r4l selftest

prepare:
	./scripts/prepare.sh

report: build
	./target/release/r4l report > docs/gap-report.txt
	@echo "rapport écrit dans docs/gap-report.txt"

preflight: build
	./scripts/preflight.sh

clean:
	cargo clean
	rm -rf /tmp/r4l
