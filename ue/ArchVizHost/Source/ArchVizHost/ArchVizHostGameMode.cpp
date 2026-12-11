// SPDX-License-Identifier: MIT

#include "ArchVizHostGameMode.h"

#include "ArchVizHud.h"
#include "ArchVizPawn.h"
#include "ArchVizViewer.h"
#include "GameFramework/PlayerController.h"
#include "ArchVizSpike.h"
#include "Components/SceneComponent.h"
#include "Dom/JsonObject.h"
#include "Engine/World.h"
#include "GameFramework/Actor.h"
#include "Misc/CommandLine.h"
#include "Misc/FileHelper.h"
#include "Misc/Parse.h"
#include "Serialization/JsonSerializer.h"
#include "Serialization/JsonWriter.h"

DEFINE_LOG_CATEGORY_STATIC(LogArchVizHost, Log, All);

namespace
{
	TSharedRef<FJsonValue> Point(const FVector& V)
	{
		return MakeShared<FJsonValueArray>(TArray<TSharedPtr<FJsonValue>>{
			MakeShared<FJsonValueNumber>(V.X), MakeShared<FJsonValueNumber>(V.Y), MakeShared<FJsonValueNumber>(V.Z) });
	}

	/** Positions and bounds as the components in the world have them. */
	FString Report(const ArchViz::FLoadResult& Loaded, const FString& Error)
	{
		const TSharedRef<FJsonObject> Root = MakeShared<FJsonObject>();
		if (Error.IsEmpty())
		{
			Root->SetField(TEXT("error"), MakeShared<FJsonValueNull>());
		}
		else
		{
			Root->SetStringField(TEXT("error"), Error);
		}
		TArray<TSharedPtr<FJsonValue>> Fiducials, Elements;
		for (const TPair<FString, USceneComponent*>& Pair : Loaded.Fiducials)
		{
			const TSharedRef<FJsonObject> Item = MakeShared<FJsonObject>();
			Item->SetStringField(TEXT("name"), Pair.Key);
			Item->SetField(TEXT("position"), Point(Pair.Value->GetComponentLocation()));
			Fiducials.Add(MakeShared<FJsonValueObject>(Item));
		}
		for (const TPair<FString, USceneComponent*>& Pair : Loaded.Elements)
		{
			const FBox Box = Pair.Value->Bounds.GetBox();
			const TSharedRef<FJsonObject> Item = MakeShared<FJsonObject>();
			Item->SetStringField(TEXT("id"), Pair.Key);
			Item->SetField(TEXT("min"), Point(Box.Min));
			Item->SetField(TEXT("max"), Point(Box.Max));
			Elements.Add(MakeShared<FJsonValueObject>(Item));
		}
		Root->SetArrayField(TEXT("fiducials"), Fiducials);
		Root->SetArrayField(TEXT("elements"), Elements);
		FString Text;
		FJsonSerializer::Serialize(Root, TJsonWriterFactory<>::Create(&Text));
		return Text;
	}
}

AArchVizHostGameMode::AArchVizHostGameMode()
{
	HUDClass = AArchVizHud::StaticClass();
}

void AArchVizHostGameMode::InitGame(const FString& MapName, const FString& Options, FString& ErrorMessage)
{
	Super::InitGame(MapName, Options, ErrorMessage);
	// The spike keeps its own camera, and checks collision where a player at
	// the origin would stand in the way.
	FString Spike;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizSpike="), Spike))
	{
		DefaultPawnClass = AArchVizPawn::StaticClass();
	}
}

void AArchVizHostGameMode::BeginPlay()
{
	Super::BeginPlay();

	FString Spike;
	if (FParse::Value(FCommandLine::Get(), TEXT("ArchVizSpike="), Spike))
	{
		GetWorld()->SpawnActor<AArchVizSpike>();
		return;
	}

	FString Package;
	if (!FParse::Value(FCommandLine::Get(), TEXT("ArchVizPackage="), Package))
	{
		return;
	}
	AArchVizViewer* Viewer = GetWorld()->SpawnActor<AArchVizViewer>();
	FString Error;
	const bool Opened = Viewer->Open(Package, Error);
	const ArchViz::FLoadResult& Loaded = Viewer->Loaded();
	if (Opened)
	{
		UE_LOG(LogArchVizHost, Display, TEXT("Loaded %d elements and %d fiducials from %s"),
			Loaded.Elements.Num(), Loaded.Fiducials.Num(), *Package);
	}
	else
	{
		UE_LOG(LogArchVizHost, Error, TEXT("%s"), *Error);
	}
	const APlayerController* Player = GetWorld()->GetFirstPlayerController();
	if (AArchVizPawn* Pawn = Player ? Player->GetPawn<AArchVizPawn>() : nullptr)
	{
		// A package that failed to load can be fixed and loaded with R.
		Pawn->SetViewer(Viewer);
		Pawn->GoToStart();
	}
	else
	{
		UE_LOG(LogArchVizHost, Error, TEXT("no player to walk the scene"));
	}

	FString ReportFile;
	if (FParse::Value(FCommandLine::Get(), TEXT("ArchVizReport="), ReportFile))
	{
		if (!FFileHelper::SaveStringToFile(Report(Loaded, Error), *ReportFile,
				FFileHelper::EEncodingOptions::ForceUTF8WithoutBOM))
		{
			UE_LOG(LogArchVizHost, Error, TEXT("cannot write %s"), *ReportFile);
		}
		FPlatformMisc::RequestExit(false);
	}
}
