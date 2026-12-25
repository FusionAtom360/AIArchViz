// SPDX-License-Identifier: MIT
// The parts of scene.json that place model files (T-516): an element's
// `rotation` and a model slot's `models`.

#include "ArchVizLoadCommon.h"

#include "Dom/JsonObject.h"
#include "Misc/Paths.h"
#include "Serialization/JsonReader.h"
#include "Serialization/JsonSerializer.h"

namespace ArchViz
{
	namespace
	{
		bool Fail(FString& Error, const FString& Why)
		{
			Error = Why;
			return false;
		}

		/** An element's `tilt`: its slope direction, rise over run and pivot. */
		bool ParseTilt(const FJsonObject& Object, FTilt& Out)
		{
			FString Toward;
			double Rise = 0, Run = 0, X = 0, Y = 0, Z = 0;
			const TArray<TSharedPtr<FJsonValue>>* About = nullptr;
			if (!Object.TryGetStringField(TEXT("toward"), Toward) || !Object.TryGetNumberField(TEXT("rise"), Rise) ||
				!Object.TryGetNumberField(TEXT("run"), Run) || !Object.TryGetArrayField(TEXT("about"), About) ||
				About->Num() != 3 || !(*About)[0]->TryGetNumber(X) || !(*About)[1]->TryGetNumber(Y) ||
				!(*About)[2]->TryGetNumber(Z) || !(Run > 0) || !(Rise > 0))
			{
				return false;
			}
			const FVector2D Down = Toward == TEXT("pos_x") ? FVector2D(1, 0)
				: Toward == TEXT("neg_x")                  ? FVector2D(-1, 0)
				: Toward == TEXT("pos_y")                  ? FVector2D(0, 1)
				: Toward == TEXT("neg_y")                  ? FVector2D(0, -1)
														   : FVector2D::ZeroVector;
			if (Down.IsZero())
			{
				return false;
			}
			// Both directions go through the package's axes, so no hand is assumed.
			const FVector Level = WorldNmToUe(Down.X * Run, Down.Y * Run, 0).GetSafeNormal();
			const FVector Sloped = WorldNmToUe(Down.X * Run, Down.Y * Run, -Rise).GetSafeNormal();
			Out.Turn = FQuat::FindBetweenNormals(Level, Sloped);
			Out.About = WorldNmToUe(X, Y, Z);
			return true;
		}

		/** Whether a path names a file inside the package folder. */
		bool Inside(const FString& Path)
		{
			return !Path.IsEmpty() && FPaths::IsRelative(Path) && !Path.StartsWith(TEXT("/")) &&
				!Path.StartsWith(TEXT("\\")) && !Path.Contains(TEXT(":")) && !Path.Contains(TEXT(".."));
		}
	}

	bool ParseModelFields(const FString& Json, FScene& Scene, FString& Error)
	{
		TSharedPtr<FJsonObject> Root;
		if (!FJsonSerializer::Deserialize(TJsonReaderFactory<>::Create(Json), Root) || !Root.IsValid())
		{
			return Fail(Error, TEXT("scene.json is not a JSON object"));
		}
		// ParseScene has checked the lists; they are in the same order.
		const TArray<TSharedPtr<FJsonValue>>* Elements = nullptr;
		if (Root->TryGetArrayField(TEXT("elements"), Elements) && Elements->Num() == Scene.Elements.Num())
		{
			for (int32 I = 0; I < Scene.Elements.Num(); ++I)
			{
				const TSharedPtr<FJsonObject>* Element = nullptr;
				double Turns = 0;
				const TSharedPtr<FJsonObject>* Tilt = nullptr;
				if ((*Elements)[I]->TryGetObject(Element) && (*Element)->TryGetObjectField(TEXT("tilt"), Tilt))
				{
					FTilt Parsed;
					if (!ParseTilt(**Tilt, Parsed))
					{
						return Fail(Error, FString::Printf(
							TEXT("scene.json: the tilt of '%s' is malformed"), *Scene.Elements[I].Id));
					}
					Scene.Elements[I].Tilt = Parsed;
				}
				// null for every GLB that is not a model file.
				if ((*Elements)[I]->TryGetObject(Element) && (*Element)->TryGetNumberField(TEXT("rotation"), Turns))
				{
					if (!(Turns >= 0 && Turns <= 3) || Turns != FMath::FloorToDouble(Turns))
					{
						return Fail(Error, FString::Printf(
							TEXT("scene.json: rotation of '%s' is not 0 to 3 quarter turns"), *Scene.Elements[I].Id));
					}
					Scene.Elements[I].Rotation = static_cast<int32>(Turns);
				}
				const TSharedPtr<FJsonObject>* Door = nullptr;
				if ((*Elements)[I]->TryGetObject(Element) && (*Element)->TryGetObjectField(TEXT("door"), Door))
				{
					FDoor Parsed;
					if (Scene.Elements[I].Rotation < 0 || !ParseDoor(**Door, Parsed) ||
						Parsed.Leaves.ContainsByPredicate([](const FDoorLeafFile& Leaf) { return !Inside(Leaf.Mesh); }))
					{
						return Fail(Error, FString::Printf(
							TEXT("scene.json: the door of '%s' is malformed"), *Scene.Elements[I].Id));
					}
					Scene.Elements[I].Door = MoveTemp(Parsed);
				}
			}
		}
		const TArray<TSharedPtr<FJsonValue>>* Slots = nullptr;
		if (Root->TryGetArrayField(TEXT("variant_slots"), Slots) && Slots->Num() == Scene.VariantSlots.Num())
		{
			for (const TSharedPtr<FJsonValue>& Value : *Slots)
			{
				const TSharedPtr<FJsonObject>* Slot = nullptr;
				const TSharedPtr<FJsonObject>* Models = nullptr;
				FString Id;
				if (!Value->TryGetObject(Slot) || !(*Slot)->TryGetStringField(TEXT("id"), Id) ||
					!(*Slot)->TryGetObjectField(TEXT("models"), Models))
				{
					continue;
				}
				FVariantSlot* Found = Scene.VariantSlots.FindByPredicate([&](const FVariantSlot& S) { return S.Id == Id; });
				for (const auto& Option : (*Models)->Values)
				{
					FString Path;
					if (!Option.Value->TryGetString(Path) || !Inside(Path))
					{
						return Fail(Error, FString::Printf(
							TEXT("scene.json: a model file of slot '%s' leaves the package"), *Id));
					}
					if (Found)
					{
						Found->Models.Add(FString(Option.Key), Path);
					}
				}
			}
		}
		return true;
	}
}
