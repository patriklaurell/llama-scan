import Foundation
import AppKit
import Vision
import SwiftRs

@_cdecl("recognize_text")
public func recognizeText(imagePath: SRString) -> SRString {
    let path = imagePath.toString()

    guard let image = NSImage(contentsOfFile: path) else {
        return SRString("ERROR: Could not load image at \(path)")
    }

    guard let cgImage = image.cgImage(forProposedRect: nil, context: nil, hints: nil) else {
        return SRString("ERROR: Could not create CGImage")
    }

    var recognizedText = ""
    let semaphore = DispatchSemaphore(value: 0)

    let request = VNRecognizeTextRequest { request, error in
        defer { semaphore.signal() }

        if let error = error {
            recognizedText = "ERROR: \(error.localizedDescription)"
            return
        }

        guard let observations = request.results as? [VNRecognizedTextObservation] else {
            return
        }

        for observation in observations {
            if let candidate = observation.topCandidates(1).first {
                recognizedText += candidate.string + "\n"
            }
        }
    }

    request.recognitionLevel = .accurate
    request.usesLanguageCorrection = true

    let handler = VNImageRequestHandler(cgImage: cgImage, options: [:])

    do {
        try handler.perform([request])
        semaphore.wait()
    } catch {
        return SRString("ERROR: \(error.localizedDescription)")
    }

    return SRString(recognizedText.trimmingCharacters(in: .whitespacesAndNewlines))
}
