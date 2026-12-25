// SPDX-License-Identifier: MIT
// Writes a test package's manifest.sha256, as the export does (T-642).

#pragma once

#if WITH_DEV_AUTOMATION_TESTS

#include "ArchVizAssets.h"
#include "HAL/FileManager.h"
#include "Misc/FileHelper.h"
#include "Misc/Paths.h"

namespace ArchViz::Tests
{
	/**
	 * A line for every file of the folder but selections.json; `Extra` follows
	 * them, to make a manifest that differs without a file changing.
	 */
	inline bool Seal(const FString& Dir, const TCHAR* Extra = TEXT(""))
	{
		TArray<FString> Files;
		IFileManager::Get().FindFilesRecursive(Files, *Dir, TEXT("*.*"), true, false);
		Files.Sort();
		FString Text;
		for (const FString& File : Files)
		{
			FString Path = File;
			FPaths::MakePathRelativeTo(Path, *(Dir + TEXT("/")));
			TArray<uint8> Bytes;
			if (Path == TEXT("manifest.sha256") || Path == TEXT("selections.json") ||
				!FFileHelper::LoadFileToArray(Bytes, *File))
			{
				continue;
			}
			Text += Sha256Hex(Bytes) + TEXT("  ") + Path + TEXT("\n");
		}
		return FFileHelper::SaveStringToFile(
			Text + Extra, *(Dir / TEXT("manifest.sha256")), FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM);
	}
}

#endif
