# buildf3d

buildf3d is a Python package for reading Autodesk Fusion F3D and F3Z files locally. It exposes a Rust parser through a Python API and a command-line tool. Both run independently of Autodesk Fusion and cloud services.

- List and read ZIP members, and verify their uncompressed sizes and CRCs. Supports Stored, Deflate, and Zstandard compression.
- Read F3D manifests, assets, segments, and preview images.
- List documents in an F3Z package, identify the root document, and inspect and validate XREF and DERIVED references.
- Read the components, occurrences, and bodies of a design, and place every occurrence of an F3D or F3Z, including linked documents.
- Read the appearances of bodies, occurrences, and faces, and the colour each placed body shows.
- Read the canvases of a design: the images it places on a plane of a component, and where they lie.
- Read which way is up in a design: the up direction and the front direction of its named views.

## Installation

buildf3d requires standard CPython 3.11 or later. Install the wheel for your platform, or build from source with Rust and a C compiler. [Supported platforms and installation](docs/distribution.md)

## Usage

```python
import buildf3d

archive = buildf3d.readfile("model.f3d")
document = archive.read_document()
if document.manifest is not None:
    print(document.manifest.name)
report = archive.verify()
print(report.status, report.members_verified)
```

```bash
buildf3d inspect model.f3d --document --json
buildf3d inspect assembly.f3z --package --json
buildf3d inspect assembly.f3z --assembly --json
buildf3d verify assembly.f3z --json
```

F3Z verification includes the embedded F3D archives. To verify only the outer ZIP, pass `--outer-only` on the command line or call `verify(recursive=False)` in Python. [Python API, CLI, and JSON reference](docs/api.md) · [Python example](examples/inspect_fusion.py)

## Scope

buildf3d provides read-only access to archive structure, document metadata, and the component tree of a design. F3Z document references describe dependencies between designs. Bodies name the ASM blob and key that hold their geometry. Decoding that B-rep, design history, and STEP or GLB conversion are outside the current scope.

Opening an archive reads its ZIP index. Call `verify()` to check every member's CRC and size.

## License

buildf3d is licensed under the MIT License. Distributions include dependency notices and credits for the format references. [MIT License](LICENSE) · [Third-party notices](THIRD_PARTY_NOTICES.txt) · [Rust standard library notices](RUST_STDLIB_COPYRIGHT.html)
