# rshred

## Building

### Development build
```
cargo tauri dev
```

### Production build
```
cargo tauri build --no-bundle -no-sign
```

## Development

There is a provided devcontainer, in the compose file there is a way to pass a block device to the container for testing pourposes.
If you use it, make sure to mount it to the save /dev/ path as in your system, since it gets the path info from sysfs /sys/. 

