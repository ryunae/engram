// 첨부(PDF·그림)에서 글을 뽑는 도우미. 맥 기본 프레임워크만 쓴다(PDFKit, Vision).
//
//   engram-ocr <파일> [초]
//
// PDF 는 쪽마다 글자층을 먼저 읽고, 글자층이 없는(거의 빈) 쪽만 그림으로 그려 Vision 으로 읽는다. 그림 파일은 바로 Vision 이다.
// 표준 출력에 JSON 한 줄: {"pages": [{"n": 1, "by": "pdf"|"ocr", "text": "…"}], "cut": false}
// `초` 가 지나면 남은 쪽은 읽지 않고 `cut` 을 true 로 낸다(기본 60). 못 읽는 파일은 표준 오류에 까닭 한 줄, 종료 코드 1.
// Vision 이 실패하면(다른 프로세스가 같이 쓰는 동안 그렇다) 몇 번 다시 해 보고, 그래도 안 되면 `vision` 으로 실패한다.
// 글자가 없는 그림과 Vision 이 못 받는 아주 작은 그림은 실패가 아니라 빈 글이다.
// 빌드: swiftc -O engram-ocr.swift -o engram-ocr (bin/engram-deploy 가 릴리스에 넣는다). 부르는 쪽은 engram-api 의 ocr.rs 다.

import AppKit
import Foundation
import ImageIO
import PDFKit
import Vision

/// 글자층이 이보다 짧은 쪽은 스캔한 쪽으로 보고 그림으로도 읽어 긴 쪽을 쓴다(쪽 번호만 글자인 스캔본).
let thinLayer = 16
/// 쪽을 그림으로 그릴 때 긴 변의 픽셀 수.
let renderSide = 2200.0

/// Vision 이 실패했을 때 다시 해 보기 전에 쉬는 초. 다 쓰면 실패로 끝낸다.
let retryWaits = [0.5, 1.0, 2.0, 4.0]

func fail(_ why: String) -> Never {
    FileHandle.standardError.write((why + "\n").data(using: .utf8)!)
    exit(1)
}

func recognize(_ image: CGImage) -> String {
    // Vision 은 한 변이 2픽셀 이하인 그림을 오류로 돌려준다. 그런 그림에는 글자가 없다
    guard image.width > 2, image.height > 2 else { return "" }
    var waits = retryWaits[...]
    while true {
        let request = VNRecognizeTextRequest()
        request.recognitionLevel = .accurate
        request.recognitionLanguages = ["ko-KR", "en-US"]
        request.usesLanguageCorrection = true
        do {
            try VNImageRequestHandler(cgImage: image, options: [:]).perform([request])
            return (request.results ?? []).compactMap { $0.topCandidates(1).first?.string }.joined(separator: "\n")
        } catch {
            guard let wait = waits.popFirst() else { fail("vision") }
            Thread.sleep(forTimeInterval: wait)
        }
    }
}

func trimmed(_ s: String?) -> String {
    (s ?? "").trimmingCharacters(in: .whitespacesAndNewlines)
}

let args = CommandLine.arguments
guard args.count >= 2 else { fail("쓰는 법: engram-ocr <파일> [초]") }
let url = URL(fileURLWithPath: args[1])
let seconds = args.count >= 3 ? (Double(args[2]) ?? 60) : 60
let deadline = Date().addingTimeInterval(seconds)

var pages: [[String: Any]] = []
var cut = false

if let doc = PDFDocument(url: url) {
    if doc.isLocked { fail("locked") }
    for n in 0..<doc.pageCount {
        guard let page = doc.page(at: n) else { continue }
        var text = trimmed(page.string)
        var by = "pdf"
        if text.count < thinLayer {
            if Date() >= deadline {
                cut = true
                break
            }
            // thumbnail 은 쪽의 회전과 비율을 지켜 그린다
            let shot = page.thumbnail(of: NSSize(width: renderSide, height: renderSide), for: .mediaBox)
            if let image = shot.cgImage(forProposedRect: nil, context: nil, hints: nil) {
                let seen = trimmed(recognize(image))
                if seen.count > text.count {
                    text = seen
                    by = "ocr"
                }
            }
        }
        pages.append(["n": n + 1, "by": by, "text": text])
    }
} else if let source = CGImageSourceCreateWithURL(url as CFURL, nil), let image = CGImageSourceCreateImageAtIndex(source, 0, nil) {
    pages.append(["n": 1, "by": "ocr", "text": trimmed(recognize(image))])
} else {
    fail("unsupported")
}

let out = try JSONSerialization.data(withJSONObject: ["pages": pages, "cut": cut])
FileHandle.standardOutput.write(out)
FileHandle.standardOutput.write("\n".data(using: .utf8)!)
