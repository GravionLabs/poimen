// Writes the options of `xcodebuild -exportArchive` for App Store Connect (mobile/README.md, "TestFlight").
// Usage: export-options.mjs <team id> <file>
// The file holds the team id: write it outside the repository.
import { writeFileSync } from "node:fs";

const [team = "", file, ...rest] = process.argv.slice(2);
if (!file || rest.length > 0) {
  console.error("usage: export-options.mjs <team id> <file>");
  process.exit(1);
}
if (!/^[A-Z0-9]{10}$/.test(team)) {
  console.error("the team id is not 10 capital letters and digits");
  process.exit(1);
}

// `destination` export: nothing is uploaded. Xcode keeps the build number of set-version.mjs.
writeFileSync(
  file,
  `<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>method</key>
	<string>app-store-connect</string>
	<key>destination</key>
	<string>export</string>
	<key>signingStyle</key>
	<string>automatic</string>
	<key>teamID</key>
	<string>${team}</string>
	<key>manageAppVersionAndBuildNumber</key>
	<false/>
</dict>
</plist>
`,
);
