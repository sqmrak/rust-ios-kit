.PHONY: build release test check clean

build:
	cargo build
	cd gui && cargo build

release:
	cargo build --release
	cd gui && cargo build --release

test:
	cargo test
	cd gui && cargo test --release

check: release test

clean:
	cargo clean
	cd gui && cargo clean
