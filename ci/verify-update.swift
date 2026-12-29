import Foundation
import CryptoKit

func require(_ condition: Bool, _ why: String) {
  guard condition else {
    FileHandle.standardError.write(Data(("Update verification failed · " + why + "\n").utf8))
    exit(1)
  }
}

let args = CommandLine.arguments
require(args.count == 4, "expected app, archive and appcast paths")
let info = try Data(contentsOf: URL(fileURLWithPath: args[1] + "/Contents/Info.plist"))
let plist = try PropertyListSerialization.propertyList(from: info, format: nil) as! [String: Any]
let feed = "https://github.com/jagajaga/rr-diagnostics/releases/latest/download/appcast.xml"
let bundle = "io.github.jagajaga.rrdiagnostics"
require(plist["CFBundleIdentifier"] as? String == bundle && plist["SUFeedURL"] as? String == feed, "app identity")
for flag in ["SURequireFeedBundleIdentifier", "SURequireSignedFeed", "SUVerifyUpdateBeforeExtraction"] {
  require(plist[flag] as? Bool == true, flag)
}
require(plist["SUAllowsAutomaticUpdates"] as? Bool == false, "installation must require confirmation")
let key = try Curve25519.Signing.PublicKey(rawRepresentation: Data(base64Encoded: plist["SUPublicEDKey"] as! String)!)
let file = try Data(contentsOf: URL(fileURLWithPath: args[3]))
let marker = Data("<!-- sparkle-signatures:\n".utf8)
guard let split = file.range(of: marker, options: .backwards) else { require(false, "unsigned feed"); exit(1) }
let trailer = String(decoding: file[split.upperBound...], as: UTF8.self).split(separator: "\n")
require(trailer.count == 3 && trailer[0].hasPrefix("edSignature: ") && trailer[1] == "length: \(split.lowerBound)" && trailer[2] == "-->", "feed trailer")
let signedData = file.prefix(split.lowerBound)
let sig = Data(base64Encoded: String(trailer[0].dropFirst("edSignature: ".count))) ?? Data()
require(key.isValidSignature(sig, for: signedData), "feed signature")
let xml = try XMLDocument(data: file)
func value(_ path: String) throws -> String {
  let matches = try xml.nodes(forXPath: "/rss/channel/" + path)
  require(matches.count == 1, "missing or ambiguous " + path)
  return matches[0].stringValue ?? ""
}
let version = plist["CFBundleShortVersionString"] as! String
let build = plist["CFBundleVersion"] as! String
require(try value("sparkle:bundleIdentifier") == bundle, "feed identity")
require(try value("item/sparkle:version") == build, "build number")
require(try value("item/sparkle:shortVersionString") == version, "version")
let url = "https://github.com/jagajaga/rr-diagnostics/releases/download/v\(version)/RRDiagnostics-arm64.zip"
require(try value("item/enclosure/@url") == url, "download URL")
let archive = try Data(contentsOf: URL(fileURLWithPath: args[2]))
require(try value("item/enclosure/@length") == String(archive.count), "download length")
let archiveSig = try value("item/enclosure/@sparkle:edSignature")
require(key.isValidSignature(Data(base64Encoded: archiveSig) ?? Data(), for: archive), "archive signature")
print("Signed update verified · \(version) (\(build))")
